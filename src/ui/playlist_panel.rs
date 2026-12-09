use crate::live_monitor::{ChannelLiveInfo, parse_streamer_channel};
use crate::palette::{Theme, with_alpha};
use crate::playback_store::{PlaybackStore, is_in_credits_zone};
use crate::playlist::{LoopMode, PlaylistItem};
use crate::streaming::{is_stream_url, stream_host_label};
use crate::temp_video_cache::{TempDownloadStatus, TempVideoCache};
use crate::ui::history_library_modal::{HistoryEntry, LibraryEntry};
use crate::ui::icons::{LucideIcon, animated_lucide_icon, lucide_icon};
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, ScrollWheelEvent, Window, div, prelude::*, px,
    relative, rgb, rgba,
};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PlaylistPanelTab {
    #[default]
    Queue,
    Recent,
    Library,
}

pub enum PlaylistPanelAction {
    SwitchTab(PlaylistPanelTab),
    PlayIndex(usize),
    RemoveIndex(usize),
    OpenTarget {
        target: String,
        is_stream: bool,
    },
    AddToPlaylist {
        target: String,
        title: String,
        is_stream: bool,
    },
    ToggleLibrary {
        target: String,
        title: String,
    },
    ToggleNotifyLive(String),
    AddFiles,
    AddFolder,
    ClearAll,
    ToggleShuffle,
    CycleLoop,
    ConfirmSwitchToNewList,
    DismissSwitchPrompt,
    Close,
    ScrollDelta(i32),
    OpenContextMenu {
        x: f32,
        y: f32,
        queue_index: Option<usize>,
    },
    DismissContextMenu,
}

pub struct PlaylistPanelProps<'a> {
    pub active_tab: PlaylistPanelTab,
    pub items: &'a [PlaylistItem],
    pub history: &'a [HistoryEntry],
    pub library: &'a [LibraryEntry],
    pub live_statuses: &'a HashMap<String, ChannelLiveInfo>,
    pub current_index: Option<usize>,
    pub loop_mode: LoopMode,
    pub shuffle: bool,
    pub scroll_offset: usize,
    pub confirm_switch_prompt: bool,
    pub progress: &'a PlaybackStore,
    pub temp_cache: &'a TempVideoCache,
    pub current_time_pos: f64,
    pub current_duration: f64,
    pub has_media: bool,
    pub show_bar: bool,
    pub win_width: f32,
    pub win_height: f32,
    pub theme: &'a Theme,
}

fn truncate_title(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub fn render_playlist_panel<V: 'static>(
    props: PlaylistPanelProps<'_>,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, PlaylistPanelAction, &mut Window, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let t = props.theme;
    let panel_w = (props.win_width * 0.34).clamp(290.0, 390.0);
    let bottom_offset = if props.has_media && props.show_bar {
        76.0
    } else {
        0.0
    };
    let prompt_h = if props.confirm_switch_prompt && props.active_tab == PlaylistPanelTab::Queue {
        66.0
    } else {
        0.0
    };
    let toolbar_h = if props.active_tab == PlaylistPanelTab::Queue {
        42.0
    } else {
        0.0
    };

    let available_h = (props.win_height - bottom_offset - 62.0 - toolbar_h - prompt_h).max(160.0);
    let row_est = if props.active_tab == PlaylistPanelTab::Queue
        && props.items.iter().any(|it| is_stream_url(&it.path))
    {
        38.0
    } else {
        32.0
    };
    let visible_rows = ((available_h / row_est).floor() as usize).max(4);

    let total_len = match props.active_tab {
        PlaylistPanelTab::Queue => props.items.len(),
        PlaylistPanelTab::Recent => props.history.len(),
        PlaylistPanelTab::Library => props.library.len(),
    };
    let max_offset = total_len.saturating_sub(visible_rows);
    let offset = props.scroll_offset.min(max_offset);
    let end = (offset + visible_rows).min(total_len);

    let library_targets: HashSet<&str> = props.library.iter().map(|e| e.target.as_str()).collect();

    let on_tab_queue = on_action.clone();
    let on_tab_recent = on_action.clone();
    let on_tab_lib = on_action.clone();
    let header_tabs = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .px_3()
        .pt_2()
        .border_b_1()
        .border_color(rgb(t.line_separator))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_4()
                .child(
                    div()
                        .id("pl-tab-queue")
                        .pb_2()
                        .cursor_pointer()
                        .when(props.active_tab == PlaylistPanelTab::Queue, |d| {
                            d.border_b_1().border_color(rgb(t.accent))
                        })
                        .text_xs()
                        .font_weight(if props.active_tab == PlaylistPanelTab::Queue {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(rgb(if props.active_tab == PlaylistPanelTab::Queue {
                            t.text
                        } else {
                            t.text_secondary
                        }))
                        .hover(|s| s.text_color(rgb(t.text)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_tab_queue(
                                    this,
                                    PlaylistPanelAction::SwitchTab(PlaylistPanelTab::Queue),
                                    win,
                                    cx,
                                );
                            }),
                        )
                        .child(format!("Lista ({})", props.items.len())),
                )
                .child(
                    div()
                        .id("pl-tab-recent")
                        .pb_2()
                        .cursor_pointer()
                        .when(props.active_tab == PlaylistPanelTab::Recent, |d| {
                            d.border_b_1().border_color(rgb(t.accent))
                        })
                        .text_xs()
                        .font_weight(if props.active_tab == PlaylistPanelTab::Recent {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(rgb(if props.active_tab == PlaylistPanelTab::Recent {
                            t.text
                        } else {
                            t.text_secondary
                        }))
                        .hover(|s| s.text_color(rgb(t.text)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_tab_recent(
                                    this,
                                    PlaylistPanelAction::SwitchTab(PlaylistPanelTab::Recent),
                                    win,
                                    cx,
                                );
                            }),
                        )
                        .child(format!("Reciente ({})", props.history.len())),
                )
                .child(
                    div()
                        .id("pl-tab-library")
                        .pb_2()
                        .cursor_pointer()
                        .when(props.active_tab == PlaylistPanelTab::Library, |d| {
                            d.border_b_1().border_color(rgb(t.accent))
                        })
                        .text_xs()
                        .font_weight(if props.active_tab == PlaylistPanelTab::Library {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(rgb(if props.active_tab == PlaylistPanelTab::Library {
                            t.text
                        } else {
                            t.text_secondary
                        }))
                        .hover(|s| s.text_color(rgb(t.text)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_tab_lib(
                                    this,
                                    PlaylistPanelAction::SwitchTab(PlaylistPanelTab::Library),
                                    win,
                                    cx,
                                );
                            }),
                        )
                        .child(format!("Biblioteca ({})", props.library.len())),
                ),
        )
        .child({
            let on_action = on_action.clone();
            div()
                .id("btn-close-playlist")
                .w(px(22.0))
                .h(px(22.0))
                .rounded_sm()
                .bg(rgb(t.bg_button))
                .hover(|s| s.bg(rgb(t.bg_hover)))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        cx.stop_propagation();
                        on_action(this, PlaylistPanelAction::Close, win, cx);
                    }),
                )
                .child(lucide_icon(LucideIcon::X, 12.0, t.text_secondary))
        });

    let has_items = !props.items.is_empty();
    let loop_active = props.loop_mode != LoopMode::Off;
    let loop_icon = match props.loop_mode {
        LoopMode::One => LucideIcon::Repeat1,
        LoopMode::Off | LoopMode::All => LucideIcon::Repeat,
    };
    let loop_anim_key: u64 = match props.loop_mode {
        LoopMode::Off => 0,
        LoopMode::All => 1,
        LoopMode::One => 2,
    };

    let toolbar = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(rgb(t.line_separator))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child({
                    let on_action = on_action.clone();
                    div()
                        .id("pl-add")
                        .h(px(26.0))
                        .px_2()
                        .rounded_sm()
                        .cursor_pointer()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .text_xs()
                        .bg(rgb(t.bg_add_sub))
                        .hover(|s| s.bg(rgb(t.bg_add_sub_hover)))
                        .text_color(rgb(t.text))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_action(this, PlaylistPanelAction::AddFiles, win, cx);
                            }),
                        )
                        .child(lucide_icon(LucideIcon::Plus, 12.0, t.text))
                        .child("Añadir")
                })
                .child({
                    let on_action = on_action.clone();
                    div()
                        .id("pl-add-folder")
                        .h(px(26.0))
                        .px_2()
                        .rounded_sm()
                        .cursor_pointer()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .text_xs()
                        .bg(rgb(t.bg_add_sub))
                        .hover(|s| s.bg(rgb(t.bg_add_sub_hover)))
                        .text_color(rgb(t.text))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_action(this, PlaylistPanelAction::AddFolder, win, cx);
                            }),
                        )
                        .child(lucide_icon(LucideIcon::FolderPlus, 12.0, t.text))
                        .child("Carpeta")
                })
                .child({
                    let on_action = on_action.clone();
                    let clear_color = if has_items { t.text } else { t.text_secondary };
                    div()
                        .id("pl-clear")
                        .h(px(26.0))
                        .px_2()
                        .rounded_sm()
                        .cursor_pointer()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .text_xs()
                        .bg(rgb(t.bg_button))
                        .hover(|s| s.bg(rgb(t.bg_hover)))
                        .text_color(rgb(clear_color))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_action(this, PlaylistPanelAction::ClearAll, win, cx);
                            }),
                        )
                        .child(lucide_icon(LucideIcon::Trash2, 12.0, clear_color))
                        .child("Limpiar")
                }),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child({
                    let on_action = on_action.clone();
                    let icon_color = if props.shuffle {
                        t.accent
                    } else {
                        t.text_secondary
                    };
                    div()
                        .id("pl-shuffle")
                        .w(px(26.0))
                        .h(px(26.0))
                        .rounded_sm()
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .border_1()
                        .border_color(if props.shuffle {
                            rgb(t.accent)
                        } else {
                            rgb(t.bg_button)
                        })
                        .bg(if props.shuffle {
                            rgb(t.bg_selected)
                        } else {
                            rgb(t.bg_button)
                        })
                        .hover(|s| s.bg(rgb(t.bg_hover)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_action(this, PlaylistPanelAction::ToggleShuffle, win, cx);
                            }),
                        )
                        .child(animated_lucide_icon(
                            ("pl-shuffle-anim", props.shuffle as u64),
                            LucideIcon::Shuffle,
                            13.0,
                            icon_color,
                        ))
                })
                .child({
                    let on_action = on_action.clone();
                    let icon_color = if loop_active {
                        t.accent
                    } else {
                        t.text_secondary
                    };
                    div()
                        .id("pl-loop")
                        .w(px(26.0))
                        .h(px(26.0))
                        .rounded_sm()
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .border_1()
                        .border_color(if loop_active {
                            rgb(t.accent)
                        } else {
                            rgb(t.bg_button)
                        })
                        .bg(if loop_active {
                            rgb(t.bg_selected)
                        } else {
                            rgb(t.bg_button)
                        })
                        .hover(|s| s.bg(rgb(t.bg_hover)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_action(this, PlaylistPanelAction::CycleLoop, win, cx);
                            }),
                        )
                        .child(animated_lucide_icon(
                            ("pl-loop-anim", loop_anim_key),
                            loop_icon,
                            13.0,
                            icon_color,
                        ))
                }),
        );

    let switch_prompt = div()
        .px_3()
        .py_2()
        .bg(rgb(t.bg_selected))
        .border_b_1()
        .border_color(rgb(t.line_separator))
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            div()
                .text_xs()
                .text_color(rgb(t.text))
                .child("Lista nueva cargada. ¿Cambiar al nuevo video?"),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child({
                    let on_action = on_action.clone();
                    div()
                        .id("pl-confirm-switch")
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .bg(rgb(t.bg_play))
                        .hover(|s| s.bg(rgb(t.bg_play_hover)))
                        .text_color(rgb(t.text))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_action(
                                    this,
                                    PlaylistPanelAction::ConfirmSwitchToNewList,
                                    win,
                                    cx,
                                );
                            }),
                        )
                        .child("▶ Reproducir")
                })
                .child({
                    let on_action = on_action.clone();
                    div()
                        .id("pl-dismiss-switch")
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .text_xs()
                        .bg(rgb(t.bg_button))
                        .hover(|s| s.bg(rgb(t.bg_hover)))
                        .text_color(rgb(t.text))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_action(this, PlaylistPanelAction::DismissSwitchPrompt, win, cx);
                            }),
                        )
                        .child("Seguir viendo")
                }),
        );

    let mut list_body = div()
        .id("playlist-scroll-body")
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .p_1p5()
        .flex()
        .flex_col()
        .gap_0p5()
        .on_scroll_wheel({
            let on_action = on_action.clone();
            cx.listener(move |this, event: &ScrollWheelEvent, win, cx| {
                let dy = f32::from(event.delta.pixel_delta(px(20.0)).y);
                if dy < 0.0 {
                    on_action(this, PlaylistPanelAction::ScrollDelta(2), win, cx);
                } else if dy > 0.0 {
                    on_action(this, PlaylistPanelAction::ScrollDelta(-2), win, cx);
                }
            })
        });

    match props.active_tab {
        PlaylistPanelTab::Queue => {
            if props.items.is_empty() {
                list_body = list_body.child(
                    div()
                        .p_3()
                        .text_xs()
                        .text_color(rgb(t.text_secondary))
                        .child("La lista está vacía. Abre un video, una URL o pulsa Añadir."),
                );
            } else {
                for idx in offset..end {
                    let item = &props.items[idx];
                    let is_current = props.current_index == Some(idx);
                    let is_url = is_stream_url(&item.path);
                    let in_library = library_targets.contains(item.path.as_str());
                    let temp_badge = if is_url {
                        match props.temp_cache.status_for(&item.path) {
                            TempDownloadStatus::Ready(_) => Some("Temp 100%".to_string()),
                            TempDownloadStatus::Downloading { progress, .. } => {
                                Some(format!("Temp {:.0}%", (progress * 100.0).clamp(0.0, 99.0)))
                            }
                            TempDownloadStatus::Idle | TempDownloadStatus::Error(_) => None,
                        }
                    } else {
                        None
                    };
                    let stored = props.progress.progress_for(&item.path);
                    let (ratio, watched) = if is_current && props.current_duration > 1.0 {
                        let live_ratio =
                            (props.current_time_pos / props.current_duration).clamp(0.0, 1.0);
                        let live_watched = stored.is_some_and(|(_, w)| w)
                            || is_in_credits_zone(props.current_time_pos, props.current_duration);
                        (live_ratio, live_watched)
                    } else {
                        stored.unwrap_or((0.0, false))
                    };
                    let show_progress_bar = !is_url && ratio > 0.02 && !watched;
                    let title = truncate_title(&item.title, if watched { 26 } else { 30 });
                    let host_label = if is_url {
                        Some(truncate_title(&stream_host_label(&item.path), 28))
                    } else {
                        None
                    };
                    let on_play = on_action.clone();
                    let on_right = on_action.clone();
                    let on_star = on_action.clone();
                    let on_remove = on_action.clone();
                    let star_target = item.path.clone();
                    let star_title = item.title.clone();

                    let title_color = if is_current || !watched {
                        rgb(t.text)
                    } else {
                        rgb(t.text_secondary)
                    };

                    let mut text_col = div().flex().flex_col().child(
                        div()
                            .text_xs()
                            .text_color(title_color)
                            .when(is_current, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .child(title),
                    );
                    if let Some(host) = host_label {
                        text_col = text_col.child(
                            div()
                                .text_xs()
                                .text_color(rgb(if is_current {
                                    t.text_time
                                } else {
                                    t.text_secondary
                                }))
                                .child(host),
                        );
                    }

                    let mut row = div()
                        .id(("pl-item", idx as u64))
                        .relative()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(if is_current {
                            rgb(t.bg_selected)
                        } else {
                            rgb(t.bg_option)
                        })
                        .hover(|s| s.bg(rgb(t.bg_option_hover)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_play(this, PlaylistPanelAction::PlayIndex(idx), win, cx);
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &gpui::MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                on_right(
                                    this,
                                    PlaylistPanelAction::OpenContextMenu {
                                        x: f32::from(ev.position.x),
                                        y: f32::from(ev.position.y),
                                        queue_index: Some(idx),
                                    },
                                    win,
                                    cx,
                                );
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .pr_2()
                                .py_1()
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .child(div().w(px(3.0)).h(px(16.0)).rounded_full().bg(
                                            if is_current {
                                                rgb(t.accent)
                                            } else {
                                                rgb(t.bg_option)
                                            },
                                        ))
                                        .when(is_url, |d| {
                                            d.child(lucide_icon(
                                                LucideIcon::Link,
                                                13.0,
                                                if is_current {
                                                    t.accent
                                                } else {
                                                    t.text_secondary
                                                },
                                            ))
                                        })
                                        .child(text_col),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap_1()
                                        .when_some(temp_badge, |d, badge| {
                                            d.child(
                                                div()
                                                    .px_1()
                                                    .py_0p5()
                                                    .rounded_sm()
                                                    .bg(rgb(t.bg_button))
                                                    .text_xs()
                                                    .text_color(rgb(t.accent))
                                                    .child(badge),
                                            )
                                        })
                                        .when(watched, |d| {
                                            d.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(rgb(t.text_secondary))
                                                    .child("Visto"),
                                            )
                                        })
                                        .child(
                                            div()
                                                .id(("pl-star", idx as u64))
                                                .w(px(20.0))
                                                .h(px(20.0))
                                                .rounded_sm()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .hover(|s| s.bg(rgb(t.bg_hover)))
                                                .text_xs()
                                                .text_color(rgb(if in_library {
                                                    t.accent
                                                } else {
                                                    t.text_secondary
                                                }))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _ev, win, cx| {
                                                        cx.stop_propagation();
                                                        on_star(
                                                            this,
                                                            PlaylistPanelAction::ToggleLibrary {
                                                                target: star_target.clone(),
                                                                title: star_title.clone(),
                                                            },
                                                            win,
                                                            cx,
                                                        );
                                                    }),
                                                )
                                                .child(if in_library { "★" } else { "☆" }),
                                        )
                                        .child(
                                            div()
                                                .id(("pl-remove", idx as u64))
                                                .w(px(20.0))
                                                .h(px(20.0))
                                                .rounded_sm()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .hover(|s| s.bg(rgb(t.bg_hover)))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _ev, win, cx| {
                                                        cx.stop_propagation();
                                                        on_remove(
                                                            this,
                                                            PlaylistPanelAction::RemoveIndex(idx),
                                                            win,
                                                            cx,
                                                        );
                                                    }),
                                                )
                                                .child(lucide_icon(
                                                    LucideIcon::X,
                                                    11.0,
                                                    t.text_secondary,
                                                )),
                                        ),
                                ),
                        );

                    if show_progress_bar {
                        row = row.child(
                            div().w_full().h(px(2.0)).bg(rgb(t.bg_button)).child(
                                div()
                                    .h_full()
                                    .w(relative(ratio as f32))
                                    .bg(rgb(if is_current {
                                        t.accent
                                    } else {
                                        t.text_secondary
                                    })),
                            ),
                        );
                    }

                    list_body = list_body.child(row);
                }
            }
        }
        PlaylistPanelTab::Recent => {
            if props.history.is_empty() {
                list_body = list_body.child(
                    div()
                        .p_3()
                        .text_xs()
                        .text_color(rgb(t.text_secondary))
                        .child("Todavía no hay reproducciones recientes."),
                );
            } else {
                for idx in offset..end {
                    let entry = &props.history[idx];
                    let in_library = library_targets.contains(entry.target.as_str());
                    let open_target = entry.target.clone();
                    let open_stream = entry.is_stream;
                    let add_target = entry.target.clone();
                    let add_title = entry.title.clone();
                    let add_stream = entry.is_stream;
                    let star_target = entry.target.clone();
                    let star_title = entry.title.clone();
                    let on_open = on_action.clone();
                    let on_star = on_action.clone();
                    let on_add = on_action.clone();

                    list_body = list_body.child(
                        div()
                            .id(("pl-recent-item", idx as u64))
                            .w_full()
                            .px_2p5()
                            .py_1p5()
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(rgb(t.bg_option))
                            .hover(|s| s.bg(rgb(t.bg_option_hover)))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    cx.stop_propagation();
                                    on_open(
                                        this,
                                        PlaylistPanelAction::OpenTarget {
                                            target: open_target.clone(),
                                            is_stream: open_stream,
                                        },
                                        win,
                                        cx,
                                    );
                                }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(t.text))
                                            .truncate()
                                            .child(truncate_title(&entry.title, 28)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(t.text_secondary))
                                            .child(entry.source_label.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .id(("pl-recent-star", idx as u64))
                                            .w(px(22.0))
                                            .h(px(22.0))
                                            .rounded_sm()
                                            .cursor_pointer()
                                            .bg(rgb(t.bg_button))
                                            .hover(|s| s.bg(rgb(t.bg_hover)))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_xs()
                                            .text_color(rgb(if in_library {
                                                t.accent
                                            } else {
                                                t.text_secondary
                                            }))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, win, cx| {
                                                    cx.stop_propagation();
                                                    on_star(
                                                        this,
                                                        PlaylistPanelAction::ToggleLibrary {
                                                            target: star_target.clone(),
                                                            title: star_title.clone(),
                                                        },
                                                        win,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child(if in_library { "★" } else { "☆" }),
                                    )
                                    .child(
                                        div()
                                            .id(("pl-recent-add", idx as u64))
                                            .px_2()
                                            .py_1()
                                            .rounded_sm()
                                            .cursor_pointer()
                                            .bg(rgb(t.bg_button))
                                            .hover(|s| s.bg(rgb(t.bg_hover)))
                                            .text_xs()
                                            .text_color(rgb(t.accent))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, win, cx| {
                                                    cx.stop_propagation();
                                                    on_add(
                                                        this,
                                                        PlaylistPanelAction::AddToPlaylist {
                                                            target: add_target.clone(),
                                                            title: add_title.clone(),
                                                            is_stream: add_stream,
                                                        },
                                                        win,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child("+ Lista"),
                                    ),
                            ),
                    );
                }
            }
        }
        PlaylistPanelTab::Library => {
            if props.library.is_empty() {
                list_body = list_body.child(
                    div()
                        .p_3()
                        .text_xs()
                        .text_color(rgb(t.text_secondary))
                        .child("Tu biblioteca está vacía. Guardá favoritos con la estrella ☆."),
                );
            } else {
                for idx in offset..end {
                    let entry = &props.library[idx];
                    let parsed_channel = parse_streamer_channel(&entry.target);
                    let is_streamer = parsed_channel.is_some();
                    let streamer_name = parsed_channel.map(|(_, ch)| ch);
                    let live_info = props.live_statuses.get(&entry.target);
                    let is_live = is_streamer && live_info.is_some_and(|s| s.is_live);

                    let open_target = entry.target.clone();
                    let open_stream = entry.is_stream;
                    let add_target = entry.target.clone();
                    let add_title = entry.title.clone();
                    let add_stream = entry.is_stream;
                    let star_target = entry.target.clone();
                    let star_title = entry.title.clone();
                    let notify_target = entry.target.clone();
                    let notify_on = entry.notify_live;

                    let on_open = on_action.clone();
                    let on_notify = on_action.clone();
                    let on_star = on_action.clone();
                    let on_add = on_action.clone();

                    let subtitle_text = if let Some(ref ch) = streamer_name {
                        if is_live {
                            format!("{} · {}", entry.source_label, ch)
                        } else {
                            format!("{} · {} · Offline", entry.source_label, ch)
                        }
                    } else {
                        entry.source_label.clone()
                    };

                    list_body = list_body.child(
                        div()
                            .id(("pl-lib-item", idx as u64))
                            .w_full()
                            .px_2p5()
                            .py_1p5()
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(rgb(t.bg_option))
                            .hover(|s| s.bg(rgb(t.bg_option_hover)))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    cx.stop_propagation();
                                    on_open(
                                        this,
                                        PlaylistPanelAction::OpenTarget {
                                            target: open_target.clone(),
                                            is_stream: open_stream,
                                        },
                                        win,
                                        cx,
                                    );
                                }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(rgb(t.text))
                                                    .truncate()
                                                    .child(truncate_title(&entry.title, 20)),
                                            )
                                            .when(is_live, |d| {
                                                d.child(
                                                    div()
                                                        .px_1()
                                                        .rounded_sm()
                                                        .bg(rgba(with_alpha(0x22c55e, 0x28)))
                                                        .text_xs()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(rgb(0x4ade80))
                                                        .child("EN VIVO"),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(t.text_secondary))
                                            .truncate()
                                            .child(subtitle_text),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1()
                                    .when(is_streamer, |d| {
                                        d.child(
                                            div()
                                                .id(("pl-lib-notify", idx as u64))
                                                .w(px(22.0))
                                                .h(px(22.0))
                                                .rounded_sm()
                                                .cursor_pointer()
                                                .bg(rgb(if notify_on {
                                                    t.bg_selected
                                                } else {
                                                    t.bg_button
                                                }))
                                                .border_1()
                                                .border_color(rgb(if notify_on {
                                                    t.accent
                                                } else {
                                                    t.bg_button
                                                }))
                                                .hover(|s| s.bg(rgb(t.bg_hover)))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_xs()
                                                .text_color(rgb(if notify_on {
                                                    t.accent
                                                } else {
                                                    t.text_secondary
                                                }))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _ev, win, cx| {
                                                        cx.stop_propagation();
                                                        on_notify(
                                                            this,
                                                            PlaylistPanelAction::ToggleNotifyLive(
                                                                notify_target.clone(),
                                                            ),
                                                            win,
                                                            cx,
                                                        );
                                                    }),
                                                )
                                                .child(if notify_on { "🔔" } else { "🔕" }),
                                        )
                                    })
                                    .child(
                                        div()
                                            .id(("pl-lib-star", idx as u64))
                                            .w(px(22.0))
                                            .h(px(22.0))
                                            .rounded_sm()
                                            .cursor_pointer()
                                            .bg(rgb(t.bg_selected))
                                            .border_1()
                                            .border_color(rgb(t.accent))
                                            .hover(|s| s.bg(rgb(t.bg_hover)))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_xs()
                                            .text_color(rgb(t.accent))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, win, cx| {
                                                    cx.stop_propagation();
                                                    on_star(
                                                        this,
                                                        PlaylistPanelAction::ToggleLibrary {
                                                            target: star_target.clone(),
                                                            title: star_title.clone(),
                                                        },
                                                        win,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child("★"),
                                    )
                                    .child(
                                        div()
                                            .id(("pl-lib-add", idx as u64))
                                            .px_2()
                                            .py_1()
                                            .rounded_sm()
                                            .cursor_pointer()
                                            .bg(rgb(t.bg_button))
                                            .hover(|s| s.bg(rgb(t.bg_hover)))
                                            .text_xs()
                                            .text_color(rgb(t.accent))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, win, cx| {
                                                    cx.stop_propagation();
                                                    on_add(
                                                        this,
                                                        PlaylistPanelAction::AddToPlaylist {
                                                            target: add_target.clone(),
                                                            title: add_title.clone(),
                                                            is_stream: add_stream,
                                                        },
                                                        win,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child("+ Lista"),
                                    ),
                            ),
                    );
                }
            }
        }
    }

    let on_panel_left = on_action.clone();
    let on_panel_right = on_action.clone();
    div()
        .id("playlist-panel")
        .occlude()
        .overflow_hidden()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev, win, cx| {
                cx.stop_propagation();
                on_panel_left(this, PlaylistPanelAction::DismissContextMenu, win, cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &gpui::MouseDownEvent, win, cx| {
                cx.stop_propagation();
                on_panel_right(
                    this,
                    PlaylistPanelAction::OpenContextMenu {
                        x: f32::from(ev.position.x),
                        y: f32::from(ev.position.y),
                        queue_index: None,
                    },
                    win,
                    cx,
                );
            }),
        )
        .absolute()
        .top_0()
        .right_0()
        .bottom(px(bottom_offset))
        .w(px(panel_w))
        .flex()
        .flex_col()
        .bg(rgba(with_alpha(t.bg_panel, 0xf2)))
        .border_l_1()
        .border_color(rgb(t.line_menu))
        .child(header_tabs)
        .when(props.active_tab == PlaylistPanelTab::Queue, |d| {
            d.child(toolbar)
        })
        .when(
            props.active_tab == PlaylistPanelTab::Queue && props.confirm_switch_prompt,
            |d| d.child(switch_prompt),
        )
        .child(list_body)
        .into_any_element()
}
