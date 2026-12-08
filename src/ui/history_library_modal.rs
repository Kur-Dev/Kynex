use crate::config::AppConfig;
use crate::live_monitor::{ChannelLiveInfo, parse_streamer_channel};
use crate::palette::{Theme, with_alpha};
use crate::streaming;
use crate::ui::icons::{LucideIcon, lucide_icon};
use gpui::prelude::FluentBuilder;
use gpui::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_HISTORY_ITEMS: usize = 120;

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn detect_source_label(target: &str) -> (bool, String) {
    let is_stream = streaming::is_stream_url(target);
    if !is_stream {
        return (false, "Local".to_string());
    }
    let low = target.to_ascii_lowercase();
    let label = if low.contains("youtube.com") || low.contains("youtu.be") {
        "YouTube"
    } else if low.contains("twitch.tv") {
        "Twitch"
    } else if low.contains("kick.com") {
        "Kick"
    } else {
        "Stream"
    };
    (true, label.to_string())
}

fn format_pos_short(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "00:00".to_string();
    }
    let total = secs as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub target: String,
    pub title: String,
    pub source_label: String,
    pub is_stream: bool,
    pub last_pos_secs: f64,
    pub duration_secs: f64,
    pub last_played_epoch: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub target: String,
    pub title: String,
    pub source_label: String,
    pub is_stream: bool,
    pub added_epoch: u64,
    #[serde(default)]
    pub notify_live: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryLibraryStore {
    pub history: Vec<HistoryEntry>,
    pub library: Vec<LibraryEntry>,
}

impl HistoryLibraryStore {
    fn file_path() -> PathBuf {
        AppConfig::app_dir().join("history_library.json")
    }

    pub fn load() -> Self {
        let Ok(raw) = fs::read_to_string(Self::file_path()) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) {
        let dir = AppConfig::app_dir();
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(Self::file_path(), json);
        }
    }

    pub fn record_play(&mut self, target: &str, title: &str, pos_secs: f64, duration_secs: f64) {
        let clean_target = target.trim();
        if clean_target.is_empty() {
            return;
        }
        let (is_stream, source_label) = detect_source_label(clean_target);
        let clean_title = if title.trim().is_empty() {
            clean_target.to_string()
        } else {
            title.trim().to_string()
        };

        self.history.retain(|h| h.target != clean_target);
        self.history.insert(
            0,
            HistoryEntry {
                target: clean_target.to_string(),
                title: clean_title.clone(),
                source_label: source_label.clone(),
                is_stream,
                last_pos_secs: pos_secs.max(0.0),
                duration_secs: duration_secs.max(0.0),
                last_played_epoch: now_epoch(),
            },
        );
        if self.history.len() > MAX_HISTORY_ITEMS {
            self.history.truncate(MAX_HISTORY_ITEMS);
        }

        if let Some(lib) = self.library.iter_mut().find(|l| l.target == clean_target) {
            if !title.trim().is_empty() {
                lib.title = clean_title;
            }
        }
        self.save();
    }

    pub fn update_progress(&mut self, target: &str, pos_secs: f64, duration_secs: f64) {
        if let Some(entry) = self.history.iter_mut().find(|h| h.target == target) {
            entry.last_pos_secs = pos_secs.max(0.0);
            if duration_secs > 0.0 {
                entry.duration_secs = duration_secs;
            }
        }
    }

    pub fn is_in_library(&self, target: &str) -> bool {
        self.library.iter().any(|l| l.target == target)
    }

    pub fn toggle_library(&mut self, target: &str, title: &str) -> bool {
        let clean_target = target.trim();
        if clean_target.is_empty() {
            return false;
        }
        if let Some(pos) = self.library.iter().position(|l| l.target == clean_target) {
            self.library.remove(pos);
            self.save();
            return false;
        }
        let (is_stream, source_label) = detect_source_label(clean_target);
        let clean_title = if title.trim().is_empty() {
            clean_target.to_string()
        } else {
            title.trim().to_string()
        };
        self.library.insert(
            0,
            LibraryEntry {
                target: clean_target.to_string(),
                title: clean_title,
                source_label,
                is_stream,
                added_epoch: now_epoch(),
                notify_live: false,
            },
        );
        self.save();
        true
    }

    pub fn toggle_notify_live(&mut self, target: &str) -> Option<bool> {
        let entry = self.library.iter_mut().find(|l| l.target == target)?;
        entry.notify_live = !entry.notify_live;
        let next = entry.notify_live;
        self.save();
        Some(next)
    }

    pub fn remove_history(&mut self, target: &str) {
        self.history.retain(|h| h.target != target);
        self.save();
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.save();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryLibraryTab {
    History,
    Library,
}

#[derive(Clone, Debug)]
pub struct HistoryLibraryModalState {
    pub open: bool,
    pub tab: HistoryLibraryTab,
    pub feedback: Option<String>,
}

impl Default for HistoryLibraryModalState {
    fn default() -> Self {
        Self {
            open: false,
            tab: HistoryLibraryTab::History,
            feedback: None,
        }
    }
}

impl HistoryLibraryModalState {
    pub fn open(&mut self) {
        self.open = true;
        self.feedback = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.feedback = None;
    }
}

#[derive(Clone, Debug)]
pub enum HistoryLibraryAction {
    Close,
    SwitchTab(HistoryLibraryTab),
    OpenItem { target: String, is_stream: bool },
    ToggleLibrary { target: String, title: String },
    ToggleNotifyLive(String),
    RefreshLiveStatus,
    RemoveHistory(String),
    ClearHistory,
}

pub fn render_history_library_modal<V: 'static>(
    state: &HistoryLibraryModalState,
    store: &HistoryLibraryStore,
    live_statuses: &HashMap<String, ChannelLiveInfo>,
    checking_live: bool,
    current_target: Option<&str>,
    current_title: Option<&str>,
    theme: &Theme,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, HistoryLibraryAction, &mut Window, &mut Context<V>) + 'static + Clone,
) -> AnyElement {
    let t = theme;
    let on_bg = on_action.clone();
    let on_close_x = on_action.clone();
    let on_close_btn = on_action.clone();
    let on_tab_hist = on_action.clone();
    let on_tab_lib = on_action.clone();
    let on_clear = on_action.clone();
    let on_refresh = on_action.clone();

    let tabs = div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .id("hl-tab-history")
                        .px_3()
                        .py_1p5()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(rgb(if state.tab == HistoryLibraryTab::History {
                            t.bg_selected
                        } else {
                            t.bg_button
                        }))
                        .hover(|s| s.bg(rgb(t.bg_hover)))
                        .border_1()
                        .border_color(rgb(if state.tab == HistoryLibraryTab::History {
                            t.accent
                        } else {
                            t.line_separator
                        }))
                        .text_xs()
                        .font_weight(if state.tab == HistoryLibraryTab::History {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(rgb(if state.tab == HistoryLibraryTab::History {
                            t.accent
                        } else {
                            t.text
                        }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                on_tab_hist(
                                    this,
                                    HistoryLibraryAction::SwitchTab(HistoryLibraryTab::History),
                                    win,
                                    cx,
                                );
                            }),
                        )
                        .child(format!("Historial ({})", store.history.len())),
                )
                .child(
                    div()
                        .id("hl-tab-library")
                        .px_3()
                        .py_1p5()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(rgb(if state.tab == HistoryLibraryTab::Library {
                            t.bg_selected
                        } else {
                            t.bg_button
                        }))
                        .hover(|s| s.bg(rgb(t.bg_hover)))
                        .border_1()
                        .border_color(rgb(if state.tab == HistoryLibraryTab::Library {
                            t.accent
                        } else {
                            t.line_separator
                        }))
                        .text_xs()
                        .font_weight(if state.tab == HistoryLibraryTab::Library {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(rgb(if state.tab == HistoryLibraryTab::Library {
                            t.accent
                        } else {
                            t.text
                        }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                on_tab_lib(
                                    this,
                                    HistoryLibraryAction::SwitchTab(HistoryLibraryTab::Library),
                                    win,
                                    cx,
                                );
                            }),
                        )
                        .child(format!("Biblioteca ({})", store.library.len())),
                ),
        )
        .child(if let Some(cur) = current_target {
            let saved = store.is_in_library(cur);
            let cur_owned = cur.to_string();
            let title_owned = current_title.unwrap_or(cur).to_string();
            let on_cur = on_action.clone();
            div()
                .id("hl-toggle-current")
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .bg(rgb(if saved { t.bg_selected } else { t.bg_button }))
                .hover(|s| s.bg(rgb(t.bg_hover)))
                .border_1()
                .border_color(rgb(if saved { t.accent } else { t.line_separator }))
                .text_xs()
                .text_color(rgb(if saved { t.accent } else { t.text }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        on_cur(
                            this,
                            HistoryLibraryAction::ToggleLibrary {
                                target: cur_owned.clone(),
                                title: title_owned.clone(),
                            },
                            win,
                            cx,
                        );
                    }),
                )
                .child(if saved {
                    "★ En Biblioteca"
                } else {
                    "☆ Guardar actual"
                })
                .into_any_element()
        } else {
            div().into_any_element()
        });

    let mut list = div()
        .id("hl-list-scroll")
        .w_full()
        .h(px(360.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1p5()
        .pr_1();

    match state.tab {
        HistoryLibraryTab::History => {
            if store.history.is_empty() {
                list = list.child(
                    div()
                        .p_4()
                        .rounded_sm()
                        .bg(rgb(t.bg_option))
                        .text_xs()
                        .text_color(rgb(t.text_secondary))
                        .child("Todavía no hay reproducciones registradas en el historial."),
                );
            } else {
                for (idx, item) in store.history.iter().enumerate() {
                    let in_lib = store.is_in_library(&item.target);
                    let open_target = item.target.clone();
                    let open_stream = item.is_stream;
                    let tog_target = item.target.clone();
                    let tog_title = item.title.clone();
                    let rem_target = item.target.clone();
                    let on_open = on_action.clone();
                    let on_tog = on_action.clone();
                    let on_rem = on_action.clone();

                    let subtitle = if item.is_stream && item.duration_secs <= 1.0 {
                        format!("{} · Stream / En vivo", item.source_label)
                    } else if item.duration_secs > 1.0 && item.last_pos_secs > 1.0 {
                        format!(
                            "{} · {} / {}",
                            item.source_label,
                            format_pos_short(item.last_pos_secs),
                            format_pos_short(item.duration_secs)
                        )
                    } else {
                        item.source_label.clone()
                    };

                    list = list.child(
                        div()
                            .id(("hl-hist-item", idx))
                            .w_full()
                            .p_2p5()
                            .rounded_sm()
                            .bg(rgb(t.bg_option))
                            .hover(|s| s.bg(rgb(t.bg_option_hover)))
                            .border_1()
                            .border_color(rgb(if in_lib { t.accent } else { t.line_separator }))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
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
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(t.text))
                                            .truncate()
                                            .child(item.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(t.text_secondary))
                                            .truncate()
                                            .child(subtitle),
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
                                            .id(("hl-hist-open", idx))
                                            .px_2p5()
                                            .py_1()
                                            .rounded_sm()
                                            .cursor_pointer()
                                            .bg(rgb(t.bg_play))
                                            .hover(|s| s.bg(rgb(t.bg_play_hover)))
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(t.text))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, win, cx| {
                                                    on_open(
                                                        this,
                                                        HistoryLibraryAction::OpenItem {
                                                            target: open_target.clone(),
                                                            is_stream: open_stream,
                                                        },
                                                        win,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child(
                                                if !item.is_stream && item.last_pos_secs > 5.0 {
                                                    "Reanudar"
                                                } else {
                                                    "Abrir"
                                                },
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id(("hl-hist-fav", idx))
                                            .px_2()
                                            .py_1()
                                            .rounded_sm()
                                            .cursor_pointer()
                                            .bg(rgb(if in_lib {
                                                t.bg_selected
                                            } else {
                                                t.bg_button
                                            }))
                                            .hover(|s| s.bg(rgb(t.bg_hover)))
                                            .border_1()
                                            .border_color(rgb(if in_lib {
                                                t.accent
                                            } else {
                                                t.line_separator
                                            }))
                                            .text_xs()
                                            .text_color(rgb(if in_lib { t.accent } else { t.text }))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, win, cx| {
                                                    on_tog(
                                                        this,
                                                        HistoryLibraryAction::ToggleLibrary {
                                                            target: tog_target.clone(),
                                                            title: tog_title.clone(),
                                                        },
                                                        win,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child(if in_lib { "★" } else { "☆" }),
                                    )
                                    .child(
                                        div()
                                            .id(("hl-hist-del", idx))
                                            .w(px(24.0))
                                            .h(px(24.0))
                                            .rounded_sm()
                                            .cursor_pointer()
                                            .bg(rgb(t.bg_button))
                                            .hover(|s| s.bg(rgb(t.bg_hover)))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, win, cx| {
                                                    on_rem(
                                                        this,
                                                        HistoryLibraryAction::RemoveHistory(
                                                            rem_target.clone(),
                                                        ),
                                                        win,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child(lucide_icon(
                                                LucideIcon::X,
                                                12.0,
                                                t.text_secondary,
                                            )),
                                    ),
                            ),
                    );
                }
            }
        }
        HistoryLibraryTab::Library => {
            if store.library.is_empty() {
                list = list.child(
                    div()
                        .p_4()
                        .rounded_sm()
                        .bg(rgb(t.bg_option))
                        .text_xs()
                        .text_color(rgb(t.text_secondary))
                        .child("Tu biblioteca está vacía. Tocá ☆ en el historial o «Guardar actual» para agregar favoritos."),
                );
            } else {
                for (idx, item) in store.library.iter().enumerate() {
                    let is_streamer = parse_streamer_channel(&item.target).is_some();
                    let live_info = live_statuses.get(&item.target);
                    let open_target = item.target.clone();
                    let open_stream = item.is_stream;
                    let notify_target = item.target.clone();
                    let tog_target = item.target.clone();
                    let tog_title = item.title.clone();
                    let on_open = on_action.clone();
                    let on_notify = on_action.clone();
                    let on_tog = on_action.clone();

                    let status_badge = if is_streamer {
                        match live_info {
                            Some(info) if info.is_live => {
                                let label = if info.viewers > 0 {
                                    format!("EN VIVO · {} esp.", info.viewers)
                                } else {
                                    "EN VIVO".to_string()
                                };
                                Some((label, true))
                            }
                            Some(_) => Some(("Offline".to_string(), false)),
                            None => Some((
                                if checking_live {
                                    "Comprobando…".to_string()
                                } else {
                                    "Offline".to_string()
                                },
                                false,
                            )),
                        }
                    } else {
                        None
                    };

                    let subtitle_text = match live_info {
                        Some(info) if info.is_live && !info.title.is_empty() => {
                            if info.category.is_empty() {
                                format!("{} · {}", item.source_label, info.title)
                            } else {
                                format!(
                                    "{} · {} · {}",
                                    item.source_label, info.category, info.title
                                )
                            }
                        }
                        _ => item.source_label.clone(),
                    };

                    list = list.child(
                        div()
                            .id(("hl-lib-item", idx))
                            .w_full()
                            .p_2p5()
                            .rounded_sm()
                            .bg(rgb(t.bg_option))
                            .hover(|s| s.bg(rgb(t.bg_option_hover)))
                            .border_1()
                            .border_color(rgb(
                                if status_badge.as_ref().is_some_and(|(_, live)| *live) {
                                    0x22c55e
                                } else {
                                    t.line_separator
                                },
                            ))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(t.text))
                                                    .truncate()
                                                    .child(item.title.clone()),
                                            )
                                            .when_some(status_badge, |d, (badge, is_live)| {
                                                d.child(
                                                    div()
                                                        .px_1p5()
                                                        .py_0p5()
                                                        .rounded_sm()
                                                        .bg(rgba(if is_live {
                                                            with_alpha(0x22c55e, 0x28)
                                                        } else {
                                                            with_alpha(t.bg_button, 0xff)
                                                        }))
                                                        .border_1()
                                                        .border_color(rgb(if is_live {
                                                            0x22c55e
                                                        } else {
                                                            t.line_separator
                                                        }))
                                                        .text_xs()
                                                        .font_weight(if is_live {
                                                            FontWeight::SEMIBOLD
                                                        } else {
                                                            FontWeight::NORMAL
                                                        })
                                                        .text_color(rgb(if is_live {
                                                            0x4ade80
                                                        } else {
                                                            t.text_secondary
                                                        }))
                                                        .child(badge),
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
                                                .id(("hl-lib-notify", idx))
                                                .px_2()
                                                .py_1()
                                                .rounded_sm()
                                                .cursor_pointer()
                                                .bg(rgb(if item.notify_live {
                                                    t.bg_selected
                                                } else {
                                                    t.bg_button
                                                }))
                                                .hover(|s| s.bg(rgb(t.bg_hover)))
                                                .border_1()
                                                .border_color(rgb(if item.notify_live {
                                                    t.accent
                                                } else {
                                                    t.line_separator
                                                }))
                                                .text_xs()
                                                .text_color(rgb(if item.notify_live {
                                                    t.accent
                                                } else {
                                                    t.text_secondary
                                                }))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _ev, win, cx| {
                                                        on_notify(
                                                            this,
                                                            HistoryLibraryAction::ToggleNotifyLive(
                                                                notify_target.clone(),
                                                            ),
                                                            win,
                                                            cx,
                                                        );
                                                    }),
                                                )
                                                .child(if item.notify_live {
                                                    "🔔 Avisar"
                                                } else {
                                                    "🔕 Avisar"
                                                }),
                                        )
                                    })
                                    .child(
                                        div()
                                            .id(("hl-lib-open", idx))
                                            .px_2p5()
                                            .py_1()
                                            .rounded_sm()
                                            .cursor_pointer()
                                            .bg(rgb(t.bg_play))
                                            .hover(|s| s.bg(rgb(t.bg_play_hover)))
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(t.text))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, win, cx| {
                                                    on_open(
                                                        this,
                                                        HistoryLibraryAction::OpenItem {
                                                            target: open_target.clone(),
                                                            is_stream: open_stream,
                                                        },
                                                        win,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child("Abrir"),
                                    )
                                    .child(
                                        div()
                                            .id(("hl-lib-fav", idx))
                                            .px_2()
                                            .py_1()
                                            .rounded_sm()
                                            .cursor_pointer()
                                            .bg(rgb(t.bg_selected))
                                            .hover(|s| s.bg(rgb(t.bg_hover)))
                                            .border_1()
                                            .border_color(rgb(t.accent))
                                            .text_xs()
                                            .text_color(rgb(t.accent))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, win, cx| {
                                                    on_tog(
                                                        this,
                                                        HistoryLibraryAction::ToggleLibrary {
                                                            target: tog_target.clone(),
                                                            title: tog_title.clone(),
                                                        },
                                                        win,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child("★"),
                                    ),
                            ),
                    );
                }
            }
        }
    }

    let has_streamers = store
        .library
        .iter()
        .any(|e| parse_streamer_channel(&e.target).is_some());

    let footer = div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .pt_1()
        .child(
            if state.tab == HistoryLibraryTab::History && !store.history.is_empty() {
                div()
                    .id("hl-clear-history")
                    .px_2p5()
                    .py_1p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .bg(rgb(t.bg_button))
                    .hover(|s| s.bg(rgb(t.bg_hover)))
                    .border_1()
                    .border_color(rgb(t.line_separator))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .text_xs()
                    .text_color(rgb(t.text))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            on_clear(this, HistoryLibraryAction::ClearHistory, win, cx);
                        }),
                    )
                    .child(lucide_icon(LucideIcon::Trash2, 13.0, t.text))
                    .child("Limpiar historial")
                    .into_any_element()
            } else if state.tab == HistoryLibraryTab::Library && has_streamers {
                div()
                    .id("hl-refresh-live")
                    .px_2p5()
                    .py_1p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .bg(rgb(t.bg_button))
                    .hover(|s| s.bg(rgb(t.bg_hover)))
                    .border_1()
                    .border_color(rgb(t.line_separator))
                    .text_xs()
                    .text_color(rgb(t.text))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            on_refresh(this, HistoryLibraryAction::RefreshLiveStatus, win, cx);
                        }),
                    )
                    .child(if checking_live {
                        "Comprobando estado…"
                    } else {
                        "Actualizar estado en vivo"
                    })
                    .into_any_element()
            } else {
                div()
                    .text_xs()
                    .text_color(rgb(t.text_secondary))
                    .child(state.feedback.clone().unwrap_or_default())
                    .into_any_element()
            },
        )
        .child(
            div()
                .id("hl-close-btn")
                .px_3()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .bg(rgb(t.bg_play))
                .hover(|s| s.bg(rgb(t.bg_play_hover)))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(t.text))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        on_close_btn(this, HistoryLibraryAction::Close, win, cx);
                    }),
                )
                .child("Cerrar"),
        );

    div()
        .id("hl-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(rgba(with_alpha(t.bg_root, 0xCC)))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev, win, cx| {
                on_bg(this, HistoryLibraryAction::Close, win, cx);
            }),
        )
        .child(
            div()
                .id("hl-modal-card")
                .w(px(720.0))
                .max_h(px(590.0))
                .p_4()
                .rounded_lg()
                .bg(rgb(t.bg_panel))
                .border_1()
                .border_color(rgb(t.line_menu))
                .shadow_lg()
                .flex()
                .flex_col()
                .gap_3()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(t.text))
                                .child("Historial y biblioteca"),
                        )
                        .child(
                            div()
                                .id("hl-close-x")
                                .w(px(26.0))
                                .h(px(26.0))
                                .rounded_sm()
                                .cursor_pointer()
                                .bg(rgb(t.bg_button))
                                .hover(|s| s.bg(rgb(t.bg_hover)))
                                .flex()
                                .items_center()
                                .justify_center()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        on_close_x(this, HistoryLibraryAction::Close, win, cx);
                                    }),
                                )
                                .child(lucide_icon(LucideIcon::X, 14.0, t.text)),
                        ),
                )
                .child(tabs)
                .child(list)
                .child(footer),
        )
        .into_any_element()
}
