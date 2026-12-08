use crate::palette::{Theme, with_alpha};
use crate::streaming::StreamPlaybackInfo;
use crate::temp_video_cache::TempDownloadStatus;
use crate::ui::icons::{LucideIcon, animated_lucide_icon, lucide_icon};
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Window, div, prelude::*, px, relative, rgb, rgba,
};

pub const CONTROLS_HEIGHT: f32 = 76.0;

#[derive(Clone, Debug)]
pub enum ControlsBarAction {
    WakeControls,
    SeekStart(f32, f32),
    SeekMove(f32, f32),
    SeekEnd(f32, f32),
    Prev,
    TogglePlay,
    Next,
    SeekRelative(f64),
    OpenFile,
    TogglePlaylist,
    ToggleThemeSelector,
    ToggleTracksMenu,
    ToggleQualityMenu,
    ToggleTempDownload,
    ToggleLiveChat,
    ToggleMute,
    OpenVolumePopover,
    CloseVolumePopover,
    VolumeDragStart(f32, f32),
    VolumeDragMove(f32, f32),
    VolumeDragEnd,
    ToggleFullscreen,
}

pub struct ControlsBarProps<'a> {
    pub time_pos: f64,
    pub duration: f64,
    pub paused: bool,
    pub muted: bool,
    pub volume: f64,
    pub is_fullscreen: bool,
    pub has_prev: bool,
    pub has_next: bool,
    pub is_seeking: bool,
    pub is_dragging_volume: bool,
    pub volume_popover_open: bool,
    pub playlist_panel_open: bool,
    pub theme_selector_open: bool,
    pub tracks_menu_open: bool,
    pub quality_menu_open: bool,
    pub quality_label: &'a str,
    pub temp_download_status: TempDownloadStatus,
    pub can_show_live_chat: bool,
    pub live_chat_open: bool,
    pub stream_info: StreamPlaybackInfo,
    pub theme: &'a Theme,
}

fn format_time_label(seconds: f64) -> String {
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

pub fn render_controls_bar<V: 'static>(
    props: ControlsBarProps<'_>,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, ControlsBarAction, &mut Window, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let theme = props.theme;
    let vol_text = if props.muted {
        "Silencio".to_string()
    } else {
        format!("{:.0}%", props.volume)
    };

    let progress_ratio = if props.stream_info.is_live {
        1.0_f32
    } else if props.duration > 0.0 {
        (props.time_pos / props.duration).clamp(0.0, 1.0) as f32
    } else {
        0.0_f32
    };

    let mut time_cur_row = div().flex().flex_row().items_center().gap_2().child(
        div()
            .w(px(56.0))
            .text_xs()
            .text_color(rgb(theme.text_time))
            .child(format_time_label(props.time_pos)),
    );

    if props.stream_info.is_buffering {
        time_cur_row = time_cur_row.child(
            div()
                .text_xs()
                .text_color(rgb(theme.text_secondary))
                .child("Almacenando…"),
        );
    }

    let time_total = if props.stream_info.is_live {
        div()
            .px_1()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(theme.text_time))
            .child("EN DIRECTO")
    } else {
        div()
            .w(px(56.0))
            .text_xs()
            .text_color(rgb(theme.text_secondary))
            .child(format_time_label(props.duration))
    };

    let seek_bar = {
        let on_down = on_action.clone();
        let on_move = on_action.clone();
        let on_up = on_action.clone();
        let on_up_out = on_action.clone();
        let is_seeking = props.is_seeking;
        let is_live = props.stream_info.is_live;
        let is_streaming = props.stream_info.is_streaming;
        let buffered_ratio = props.stream_info.buffered_ratio.clamp(0.0, 1.0) as f32;

        let mut track = div()
            .relative()
            .w_full()
            .h(px(4.0))
            .bg(rgb(theme.bg_play))
            .rounded_full()
            .overflow_hidden();

        if is_streaming && !is_live && buffered_ratio > 0.0 {
            track = track.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(relative(buffered_ratio))
                    .bg(rgb(theme.text_secondary))
                    .rounded_full(),
            );
        }

        track = track.child(
            div()
                .relative()
                .h_full()
                .w(relative(progress_ratio))
                .bg(rgb(theme.accent))
                .rounded_full(),
        );

        let mut bar = div()
            .id("seek-bar")
            .flex_1()
            .h(px(14.0))
            .flex()
            .items_center()
            .child(track);

        if !is_live {
            bar = bar
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        let win_width = f32::from(window.viewport_size().width);
                        let x = f32::from(event.position.x);
                        on_down(this, ControlsBarAction::SeekStart(x, win_width), window, cx);
                    }),
                )
                .on_mouse_move(
                    cx.listener(move |this, event: &MouseMoveEvent, window, cx| {
                        if is_seeking {
                            cx.stop_propagation();
                            let win_width = f32::from(window.viewport_size().width);
                            let x = f32::from(event.position.x);
                            on_move(this, ControlsBarAction::SeekMove(x, win_width), window, cx);
                        }
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseUpEvent, window, cx| {
                        cx.stop_propagation();
                        if is_seeking {
                            let win_width = f32::from(window.viewport_size().width);
                            let x = f32::from(event.position.x);
                            on_up(this, ControlsBarAction::SeekEnd(x, win_width), window, cx);
                        }
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseUpEvent, window, cx| {
                        if is_seeking {
                            let win_width = f32::from(window.viewport_size().width);
                            let x = f32::from(event.position.x);
                            on_up_out(this, ControlsBarAction::SeekEnd(x, win_width), window, cx);
                        }
                    }),
                );
        }

        bar
    };

    let mut right_cluster = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .child({
            let on_action = on_action.clone();
            div()
                .id("btn-playlist-bar")
                .h(px(26.0))
                .px_2()
                .bg(if props.playlist_panel_open {
                    rgb(theme.bg_selected)
                } else {
                    rgb(theme.bg_button)
                })
                .hover(|s| s.bg(rgb(theme.bg_hover)))
                .rounded_md()
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .text_xs()
                .text_color(if props.playlist_panel_open {
                    rgb(theme.accent)
                } else {
                    rgb(theme.text)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, window, cx| {
                        cx.stop_propagation();
                        on_action(this, ControlsBarAction::TogglePlaylist, window, cx);
                    }),
                )
                .child(animated_lucide_icon(
                    ("bar-playlist-anim", props.playlist_panel_open as u64),
                    LucideIcon::ListVideo,
                    14.0,
                    if props.playlist_panel_open {
                        theme.accent
                    } else {
                        theme.text
                    },
                ))
                .child("Lista")
        })
        .child({
            let on_action = on_action.clone();
            div()
                .id("btn-theme-palette")
                .h(px(26.0))
                .px_2()
                .bg(if props.theme_selector_open {
                    rgb(theme.bg_selected)
                } else {
                    rgb(theme.bg_button)
                })
                .hover(|s| s.bg(rgb(theme.bg_hover)))
                .rounded_md()
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, window, cx| {
                        cx.stop_propagation();
                        on_action(this, ControlsBarAction::ToggleThemeSelector, window, cx);
                    }),
                )
                .child(animated_lucide_icon(
                    ("bar-theme-anim", props.theme_selector_open as u64),
                    LucideIcon::Palette,
                    14.0,
                    if props.theme_selector_open {
                        theme.accent
                    } else {
                        theme.text
                    },
                ))
        });

    if props.stream_info.is_streaming {
        let on_quality = on_action.clone();
        right_cluster = right_cluster.child(
            div()
                .id("btn-stream-quality")
                .h(px(26.0))
                .px_2()
                .bg(if props.quality_menu_open {
                    rgb(theme.bg_selected)
                } else {
                    rgb(theme.bg_button)
                })
                .hover(|s| s.bg(rgb(theme.bg_hover)))
                .rounded_md()
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .text_xs()
                .text_color(if props.quality_menu_open {
                    rgb(theme.accent)
                } else {
                    rgb(theme.text)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, window, cx| {
                        cx.stop_propagation();
                        on_quality(this, ControlsBarAction::ToggleQualityMenu, window, cx);
                    }),
                )
                .child(lucide_icon(
                    LucideIcon::SlidersHorizontal,
                    13.0,
                    if props.quality_menu_open {
                        theme.accent
                    } else {
                        theme.text
                    },
                ))
                .child(props.quality_label.to_string()),
        );

        if !props.stream_info.is_live {
            let on_temp = on_action.clone();
            let (temp_label, temp_active, temp_ready) = match &props.temp_download_status {
                TempDownloadStatus::Idle => ("Sin cortes (Temp)".to_string(), false, false),
                TempDownloadStatus::Downloading { progress, .. } => (
                    format!("Temp… {:.0}%", (*progress * 100.0).clamp(0.0, 100.0)),
                    true,
                    false,
                ),
                TempDownloadStatus::Ready(_) => ("Temporal ✓".to_string(), true, true),
                TempDownloadStatus::Error(_) => ("Reintentar Temp".to_string(), false, false),
            };
            right_cluster = right_cluster.child(
                div()
                    .id("btn-temp-download")
                    .h(px(26.0))
                    .px_2()
                    .bg(if temp_active {
                        rgb(theme.bg_selected)
                    } else {
                        rgb(theme.bg_button)
                    })
                    .hover(|s| s.bg(rgb(theme.bg_hover)))
                    .rounded_md()
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .text_xs()
                    .text_color(if temp_ready || temp_active {
                        rgb(theme.accent)
                    } else {
                        rgb(theme.text)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, window, cx| {
                            cx.stop_propagation();
                            on_temp(this, ControlsBarAction::ToggleTempDownload, window, cx);
                        }),
                    )
                    .child(temp_label),
            );
        }
    }

    if props.can_show_live_chat {
        let on_chat = on_action.clone();
        right_cluster = right_cluster.child(
            div()
                .id("btn-live-chat")
                .h(px(26.0))
                .px_2()
                .bg(if props.live_chat_open {
                    rgb(theme.bg_selected)
                } else {
                    rgb(theme.bg_button)
                })
                .hover(|s| s.bg(rgb(theme.bg_hover)))
                .rounded_md()
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .text_xs()
                .text_color(if props.live_chat_open {
                    rgb(theme.accent)
                } else {
                    rgb(theme.text)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, window, cx| {
                        cx.stop_propagation();
                        on_chat(this, ControlsBarAction::ToggleLiveChat, window, cx);
                    }),
                )
                .child(lucide_icon(
                    LucideIcon::MessageSquare,
                    13.0,
                    if props.live_chat_open {
                        theme.accent
                    } else {
                        theme.text
                    },
                ))
                .child("Chat"),
        );
    }

    right_cluster = right_cluster
        .child({
            let on_action = on_action.clone();
            div()
                .id("btn-tracks")
                .h(px(26.0))
                .px_2()
                .bg(if props.tracks_menu_open {
                    rgb(theme.bg_selected)
                } else {
                    rgb(theme.bg_button)
                })
                .hover(|s| s.bg(rgb(theme.bg_hover)))
                .rounded_md()
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .text_xs()
                .text_color(if props.tracks_menu_open {
                    rgb(theme.accent)
                } else {
                    rgb(theme.text)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, window, cx| {
                        cx.stop_propagation();
                        on_action(this, ControlsBarAction::ToggleTracksMenu, window, cx);
                    }),
                )
                .child(animated_lucide_icon(
                    ("bar-tracks-anim", props.tracks_menu_open as u64),
                    LucideIcon::Captions,
                    14.0,
                    if props.tracks_menu_open {
                        theme.accent
                    } else {
                        theme.text
                    },
                ))
                .child("Audio / Sub")
        })
        .child({
            let on_hover = on_action.clone();
            let on_click = on_action.clone();
            div()
                .id("btn-mute")
                .h(px(26.0))
                .px_2()
                .bg(rgb(theme.bg_button))
                .hover(|s| s.bg(rgb(theme.bg_hover)))
                .rounded_md()
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .text_xs()
                .text_color(if props.muted {
                    rgb(theme.text_secondary)
                } else {
                    rgb(theme.text)
                })
                .on_hover(cx.listener(move |this, hovered: &bool, win, cx| {
                    if *hovered {
                        on_hover(this, ControlsBarAction::OpenVolumePopover, win, cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, window, cx| {
                        cx.stop_propagation();
                        on_click(this, ControlsBarAction::ToggleMute, window, cx);
                    }),
                )
                .child(animated_lucide_icon(
                    ("bar-mute-anim", props.muted as u64),
                    if props.muted {
                        LucideIcon::VolumeX
                    } else {
                        LucideIcon::Volume2
                    },
                    14.0,
                    if props.muted {
                        theme.text_secondary
                    } else {
                        theme.text
                    },
                ))
                .child(vol_text)
        })
        .child({
            let on_action = on_action.clone();
            div()
                .id("btn-fs")
                .h(px(26.0))
                .px_2()
                .bg(rgb(theme.bg_button))
                .hover(|s| s.bg(rgb(theme.bg_hover)))
                .rounded_md()
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, window, cx| {
                        cx.stop_propagation();
                        on_action(this, ControlsBarAction::ToggleFullscreen, window, cx);
                    }),
                )
                .child(animated_lucide_icon(
                    ("bar-fs-anim", props.is_fullscreen as u64),
                    if props.is_fullscreen {
                        LucideIcon::Minimize2
                    } else {
                        LucideIcon::Maximize2
                    },
                    14.0,
                    theme.text,
                ))
        });

    let controls_bar = {
        let on_bar_move = on_action.clone();
        let is_seeking = props.is_seeking;

        div()
            .id("controls-bar")
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _ev, _win, cx| {
                    cx.stop_propagation();
                }),
            )
            .on_mouse_move(
                cx.listener(move |this, event: &MouseMoveEvent, window, cx| {
                    on_bar_move(this, ControlsBarAction::WakeControls, window, cx);
                    if is_seeking {
                        cx.stop_propagation();
                        let win_width = f32::from(window.viewport_size().width);
                        let x = f32::from(event.position.x);
                        on_bar_move(this, ControlsBarAction::SeekMove(x, win_width), window, cx);
                    }
                }),
            )
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(CONTROLS_HEIGHT))
            .px_4()
            .py_2()
            .flex()
            .flex_col()
            .justify_between()
            .bg(rgba(with_alpha(theme.bg_panel, 0xe6)))
            .border_t_1()
            .border_color(rgb(theme.line_bar))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(time_cur_row)
                    .child(seek_bar)
                    .child(time_total),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child({
                                let on_action = on_action.clone();
                                div()
                                    .id("btn-prev")
                                    .h(px(26.0))
                                    .px_2()
                                    .bg(rgb(theme.bg_button))
                                    .hover(|s| s.bg(rgb(theme.bg_hover)))
                                    .rounded_md()
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, window, cx| {
                                            cx.stop_propagation();
                                            on_action(this, ControlsBarAction::Prev, window, cx);
                                        }),
                                    )
                                    .child(lucide_icon(
                                        LucideIcon::SkipBack,
                                        14.0,
                                        if props.has_prev {
                                            theme.text
                                        } else {
                                            theme.text_secondary
                                        },
                                    ))
                            })
                            .child({
                                let on_action = on_action.clone();
                                div()
                                    .id("btn-play")
                                    .h(px(28.0))
                                    .px_3()
                                    .bg(rgb(theme.bg_play))
                                    .hover(|s| s.bg(rgb(theme.bg_play_hover)))
                                    .rounded_md()
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, window, cx| {
                                            cx.stop_propagation();
                                            on_action(
                                                this,
                                                ControlsBarAction::TogglePlay,
                                                window,
                                                cx,
                                            );
                                        }),
                                    )
                                    .child(animated_lucide_icon(
                                        ("bar-play-anim", props.paused as u64),
                                        if props.paused {
                                            LucideIcon::Play
                                        } else {
                                            LucideIcon::Pause
                                        },
                                        15.0,
                                        theme.text,
                                    ))
                            })
                            .child({
                                let on_action = on_action.clone();
                                div()
                                    .id("btn-next")
                                    .h(px(26.0))
                                    .px_2()
                                    .bg(rgb(theme.bg_button))
                                    .hover(|s| s.bg(rgb(theme.bg_hover)))
                                    .rounded_md()
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, window, cx| {
                                            cx.stop_propagation();
                                            on_action(this, ControlsBarAction::Next, window, cx);
                                        }),
                                    )
                                    .child(lucide_icon(
                                        LucideIcon::SkipForward,
                                        14.0,
                                        if props.has_next {
                                            theme.text
                                        } else {
                                            theme.text_secondary
                                        },
                                    ))
                            })
                            .child({
                                let on_action = on_action.clone();
                                div()
                                    .id("btn-back")
                                    .h(px(26.0))
                                    .px_2()
                                    .bg(rgb(theme.bg_button))
                                    .hover(|s| s.bg(rgb(theme.bg_hover)))
                                    .rounded_md()
                                    .cursor_pointer()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1()
                                    .text_xs()
                                    .text_color(rgb(theme.text))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, window, cx| {
                                            cx.stop_propagation();
                                            on_action(
                                                this,
                                                ControlsBarAction::SeekRelative(-10.0),
                                                window,
                                                cx,
                                            );
                                        }),
                                    )
                                    .child(lucide_icon(LucideIcon::RotateCcw, 13.0, theme.text))
                                    .child("10s")
                            })
                            .child({
                                let on_action = on_action.clone();
                                div()
                                    .id("btn-fwd")
                                    .h(px(26.0))
                                    .px_2()
                                    .bg(rgb(theme.bg_button))
                                    .hover(|s| s.bg(rgb(theme.bg_hover)))
                                    .rounded_md()
                                    .cursor_pointer()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1()
                                    .text_xs()
                                    .text_color(rgb(theme.text))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, window, cx| {
                                            cx.stop_propagation();
                                            on_action(
                                                this,
                                                ControlsBarAction::SeekRelative(10.0),
                                                window,
                                                cx,
                                            );
                                        }),
                                    )
                                    .child("10s")
                                    .child(lucide_icon(LucideIcon::RotateCw, 13.0, theme.text))
                            })
                            .child({
                                let on_action = on_action.clone();
                                div()
                                    .id("btn-open-bar")
                                    .h(px(26.0))
                                    .px_2()
                                    .bg(rgb(theme.bg_button))
                                    .hover(|s| s.bg(rgb(theme.bg_hover)))
                                    .rounded_md()
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, window, cx| {
                                            cx.stop_propagation();
                                            on_action(
                                                this,
                                                ControlsBarAction::OpenFile,
                                                window,
                                                cx,
                                            );
                                        }),
                                    )
                                    .child(lucide_icon(LucideIcon::FolderOpen, 14.0, theme.text))
                            }),
                    )
                    .child(right_cluster),
            )
    };

    if !props.volume_popover_open {
        return controls_bar.into_any_element();
    }

    let vol_ratio = (props.volume / 200.0).clamp(0.0, 1.0) as f32;
    let is_dragging_volume = props.is_dragging_volume;
    let on_pop_move = on_action.clone();
    let on_pop_hover = on_action.clone();
    let on_trk_down = on_action.clone();
    let on_trk_move = on_action.clone();
    let on_trk_up = on_action.clone();
    let on_trk_up_out = on_action;

    let vol_popover = div()
        .id("volume-popover")
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_this, _ev, _win, cx| {
                cx.stop_propagation();
            }),
        )
        .on_mouse_move(
            cx.listener(move |this, event: &MouseMoveEvent, window, cx| {
                on_pop_move(this, ControlsBarAction::WakeControls, window, cx);
                if is_dragging_volume {
                    cx.stop_propagation();
                    let win_width = f32::from(window.viewport_size().width);
                    let x = f32::from(event.position.x);
                    on_pop_move(
                        this,
                        ControlsBarAction::VolumeDragMove(x, win_width),
                        window,
                        cx,
                    );
                }
            }),
        )
        .absolute()
        .bottom(px(CONTROLS_HEIGHT))
        .right(px(16.0))
        .w(px(220.0))
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .bg(rgb(theme.bg_panel))
        .border_1()
        .border_color(rgb(theme.line_menu))
        .rounded_sm()
        .on_hover(cx.listener(move |this, hovered: &bool, win, cx| {
            if !hovered && !is_dragging_volume {
                on_pop_hover(this, ControlsBarAction::CloseVolumePopover, win, cx);
            }
        }))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .text_xs()
                .child(div().text_color(rgb(theme.text_secondary)).child("Volumen"))
                .child(
                    div()
                        .text_color(rgb(theme.accent))
                        .child(format!("{:.0}%", props.volume)),
                ),
        )
        .child(
            div()
                .id("volume-slider-track")
                .w(px(196.0))
                .h(px(14.0))
                .flex()
                .items_center()
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        let win_width = f32::from(window.viewport_size().width);
                        let x = f32::from(event.position.x);
                        on_trk_down(
                            this,
                            ControlsBarAction::VolumeDragStart(x, win_width),
                            window,
                            cx,
                        );
                    }),
                )
                .on_mouse_move(
                    cx.listener(move |this, event: &MouseMoveEvent, window, cx| {
                        if is_dragging_volume {
                            cx.stop_propagation();
                            let win_width = f32::from(window.viewport_size().width);
                            let x = f32::from(event.position.x);
                            on_trk_move(
                                this,
                                ControlsBarAction::VolumeDragMove(x, win_width),
                                window,
                                cx,
                            );
                        }
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, window, cx| {
                        cx.stop_propagation();
                        if is_dragging_volume {
                            on_trk_up(this, ControlsBarAction::VolumeDragEnd, window, cx);
                        }
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, window, cx| {
                        if is_dragging_volume {
                            on_trk_up_out(this, ControlsBarAction::VolumeDragEnd, window, cx);
                        }
                    }),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(5.0))
                        .bg(rgb(theme.bg_play))
                        .rounded_full()
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(relative(vol_ratio))
                                .bg(rgb(theme.accent))
                                .rounded_full(),
                        ),
                ),
        );

    div()
        .absolute()
        .inset_0()
        .child(controls_bar)
        .child(vol_popover)
        .into_any_element()
}
