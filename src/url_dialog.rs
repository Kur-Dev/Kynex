use crate::palette::{Theme, with_alpha};
use crate::streaming::UrlDialogError;
use crate::temp_video_cache::TempReadyEntry;
use crate::ui::icons::{LucideIcon, lucide_icon};
use crate::yt_search::{GAME_FILTER_PRESETS, SearchPlatform, SearchResultItem, YtSearchManager};
use gpui::prelude::*;
use gpui::*;
use std::collections::HashSet;

#[cfg(windows)]
unsafe extern "system" {
    fn GetKeyState(n_virt_key: i32) -> i16;
}

fn is_caps_lock_on() -> bool {
    #[cfg(windows)]
    {
        unsafe { (GetKeyState(0x14) & 1) != 0 }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlDialogMode {
    Url,
    Search,
    TempDownloads,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UrlDialogPhase {
    Editing,
    Connecting,
    ConfirmReplaceOrQueue(String),
    Error(UrlDialogError),
}

#[derive(Clone, Debug)]
pub struct UrlDialogState {
    pub open: bool,
    pub mode: UrlDialogMode,
    pub search_platform: SearchPlatform,
    pub search_game_filter: String,
    pub input: String,
    pub cursor_byte: usize,
    pub phase: UrlDialogPhase,
    pub already_loading_notice: Option<String>,
    pub connecting_notice: Option<String>,
    pub search_results: Vec<SearchResultItem>,
    pub search_loading: bool,
    pub search_error: Option<String>,
    pub search_page: usize,
    pub search_has_next: bool,
}

impl Default for UrlDialogState {
    fn default() -> Self {
        Self {
            open: false,
            mode: UrlDialogMode::Url,
            search_platform: SearchPlatform::YouTube,
            search_game_filter: String::new(),
            input: String::new(),
            cursor_byte: 0,
            phase: UrlDialogPhase::Editing,
            already_loading_notice: None,
            connecting_notice: None,
            search_results: Vec::new(),
            search_loading: false,
            search_error: None,
            search_page: 1,
            search_has_next: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum UrlDialogAction {
    SwitchMode(UrlDialogMode),
    SetSearchPlatform(SearchPlatform),
    SetGameFilter(String),
    Search(String),
    SearchPage(usize),
    Submit(String),
    PlayNow(String),
    PlayTempUrl(String),
    QueueInPlaylist { url: String, title: Option<String> },
    Cancel,
}

impl UrlDialogState {
    pub fn open_empty(&mut self) {
        self.open = true;
        self.input.clear();
        self.cursor_byte = 0;
        self.phase = UrlDialogPhase::Editing;
        self.already_loading_notice = None;
        self.connecting_notice = None;
    }

    pub fn open_with_loading_notice(&mut self, notice: String) {
        self.open = true;
        self.phase = UrlDialogPhase::Connecting;
        self.already_loading_notice = Some(notice);
    }

    pub fn set_connecting(&mut self, notice: Option<String>) {
        self.phase = UrlDialogPhase::Connecting;
        self.connecting_notice = notice;
        self.already_loading_notice = None;
    }

    pub fn set_error(&mut self, err: UrlDialogError) {
        self.phase = UrlDialogPhase::Error(err);
        self.connecting_notice = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.phase = UrlDialogPhase::Editing;
        self.already_loading_notice = None;
        self.connecting_notice = None;
    }

    pub fn handle_key_down<V>(
        &mut self,
        ev: &KeyDownEvent,
        cx: &mut Context<V>,
    ) -> Option<UrlDialogAction> {
        let key = ev.keystroke.key.as_str();
        if key == "escape" {
            return Some(UrlDialogAction::Cancel);
        }
        if self.phase != UrlDialogPhase::Editing || self.mode == UrlDialogMode::TempDownloads {
            return None;
        }
        let mods = &ev.keystroke.modifiers;
        if (mods.control || mods.platform) && !mods.alt && key.eq_ignore_ascii_case("v") {
            if let Some(item) = cx.read_from_clipboard() {
                if let Some(txt) = item.text() {
                    let clean = txt.replace(['\r', '\n'], "");
                    self.input.insert_str(self.cursor_byte, &clean);
                    self.cursor_byte += clean.len();
                }
            }
            return None;
        }
        match key {
            "enter" => {
                let text = self.input.trim().to_string();
                return match self.mode {
                    UrlDialogMode::Url => {
                        if text.is_empty() {
                            None
                        } else {
                            Some(UrlDialogAction::Submit(text))
                        }
                    }
                    UrlDialogMode::Search => Some(UrlDialogAction::Search(text)),
                    UrlDialogMode::TempDownloads => None,
                };
            }
            "backspace" => {
                if self.cursor_byte > 0 {
                    let prev = self.input[..self.cursor_byte]
                        .char_indices()
                        .next_back()
                        .map(|(i, _)| i)
                        .unwrap_or(0);
                    self.input.drain(prev..self.cursor_byte);
                    self.cursor_byte = prev;
                }
            }
            "delete" => {
                if self.cursor_byte < self.input.len() {
                    if let Some(ch) = self.input[self.cursor_byte..].chars().next() {
                        let end = self.cursor_byte + ch.len_utf8();
                        self.input.drain(self.cursor_byte..end);
                    }
                }
            }
            "space" => {
                self.input.insert(self.cursor_byte, ' ');
                self.cursor_byte += 1;
            }
            "left" => {
                if self.cursor_byte > 0 {
                    self.cursor_byte = self.input[..self.cursor_byte]
                        .char_indices()
                        .next_back()
                        .map(|(i, _)| i)
                        .unwrap_or(0);
                }
            }
            "right" => {
                if self.cursor_byte < self.input.len() {
                    if let Some(ch) = self.input[self.cursor_byte..].chars().next() {
                        self.cursor_byte += ch.len_utf8();
                    }
                }
            }
            "home" => self.cursor_byte = 0,
            "end" => self.cursor_byte = self.input.len(),
            _ => {
                let is_alt_gr = mods.control && mods.alt;
                if is_alt_gr || (!mods.control && !mods.alt) {
                    if let Some(ch) = ev.keystroke.key_char.as_deref() {
                        let clean: String = ch.chars().filter(|c| !c.is_control()).collect();
                        if !clean.is_empty() {
                            let upper = mods.shift ^ is_caps_lock_on();
                            let formatted: String = if clean.len() == 1
                                && clean
                                    .chars()
                                    .next()
                                    .is_some_and(|c| c.is_ascii_alphabetic())
                            {
                                if upper {
                                    clean.to_ascii_uppercase()
                                } else {
                                    clean.to_ascii_lowercase()
                                }
                            } else {
                                clean
                            };
                            self.input.insert_str(self.cursor_byte, &formatted);
                            self.cursor_byte += formatted.len();
                        }
                    } else if key.len() == 1 && !mods.control && !mods.alt {
                        if let Some(c) = key.chars().next().filter(|c| c.is_ascii_graphic()) {
                            let out = if c.is_ascii_alphabetic() {
                                if mods.shift ^ is_caps_lock_on() {
                                    c.to_ascii_uppercase()
                                } else {
                                    c.to_ascii_lowercase()
                                }
                            } else {
                                c
                            };
                            self.input.insert(self.cursor_byte, out);
                            self.cursor_byte += out.len_utf8();
                        }
                    }
                }
            }
        }
        None
    }
}

pub fn render_url_dialog<V: 'static>(
    state: &UrlDialogState,
    yt_search: &YtSearchManager,
    temp_ready: &[TempReadyEntry],
    theme: &Theme,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, UrlDialogAction, &mut Window, &mut Context<V>) + 'static + Clone,
) -> AnyElement {
    let t = theme;
    let ready_urls: HashSet<&str> = temp_ready.iter().map(|r| r.url.as_str()).collect();
    let on_bg = on_action.clone();

    let tabs = div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .child(mode_tab_btn(
            "url-tab-url",
            "Pegar URL",
            state.mode == UrlDialogMode::Url,
            UrlDialogMode::Url,
            t,
            cx,
            on_action.clone(),
        ))
        .child(mode_tab_btn(
            "url-tab-search",
            "Buscar (YT / Twitch / Kick)",
            state.mode == UrlDialogMode::Search,
            UrlDialogMode::Search,
            t,
            cx,
            on_action.clone(),
        ))
        .child(mode_tab_btn(
            "url-tab-temp",
            &format!("Descarga temporal ({})", temp_ready.len()),
            state.mode == UrlDialogMode::TempDownloads,
            UrlDialogMode::TempDownloads,
            t,
            cx,
            on_action.clone(),
        ));

    let body = match &state.phase {
        UrlDialogPhase::Connecting => div()
            .w_full()
            .p_4()
            .rounded_md()
            .bg(rgb(t.bg_option))
            .border_1()
            .border_color(rgb(t.line_separator))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.text))
                    .child(
                        state
                            .connecting_notice
                            .clone()
                            .unwrap_or_else(|| "Conectando con el stream...".to_string()),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(t.text_secondary))
                    .child(state.already_loading_notice.clone().unwrap_or_default()),
            )
            .into_any_element(),
        UrlDialogPhase::ConfirmReplaceOrQueue(url) => {
            let u_play = url.clone();
            let u_queue = url.clone();
            let on_p = on_action.clone();
            let on_q = on_action.clone();
            let is_temp = ready_urls.contains(url.as_str());
            div()
                .w_full()
                .p_4()
                .rounded_md()
                .bg(rgb(t.bg_option))
                .border_1()
                .border_color(rgb(t.line_separator))
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(t.text))
                        .child("Ya hay un video en reproducción"),
                )
                .child(if is_temp {
                    div()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .bg(rgba(with_alpha(t.accent, 0x22)))
                        .text_xs()
                        .text_color(rgb(t.accent))
                        .child("Este video ya está descargado temporalmente en la sesión; se reproducirá al instante.")
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            div()
                                .id("url-confirm-play")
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
                                        on_p(this, UrlDialogAction::PlayNow(u_play.clone()), win, cx);
                                    }),
                                )
                                .child("Reproducir ahora"),
                        )
                        .child(
                            div()
                                .id("url-confirm-queue")
                                .px_3()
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
                                        on_q(
                                            this,
                                            UrlDialogAction::QueueInPlaylist {
                                                url: u_queue.clone(),
                                                title: None,
                                            },
                                            win,
                                            cx,
                                        );
                                    }),
                                )
                                .child("Agregar a Lista"),
                        ),
                )
                .into_any_element()
        }
        UrlDialogPhase::Error(err) => div()
            .w_full()
            .p_4()
            .rounded_md()
            .bg(rgba(with_alpha(t.error, 0x22)))
            .border_1()
            .border_color(rgb(t.error))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.error))
                    .child("Error al conectar"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(t.text))
                    .child((*err).message()),
            )
            .into_any_element(),
        UrlDialogPhase::Editing => match state.mode {
            UrlDialogMode::Url => render_url_tab(state, &ready_urls, t, cx, on_action.clone()),
            UrlDialogMode::Search => {
                render_search_tab(state, yt_search, &ready_urls, t, cx, on_action.clone())
            }
            UrlDialogMode::TempDownloads => {
                render_temp_downloads_tab(temp_ready, t, cx, on_action.clone())
            }
        },
    };

    let on_close = on_action;
    let card_w = if state.mode == UrlDialogMode::Search && state.phase == UrlDialogPhase::Editing {
        px(780.0)
    } else {
        px(600.0)
    };

    div()
        .id("url-dialog-backdrop")
        .absolute()
        .inset_0()
        .bg(rgba(with_alpha(t.bg_root, 0xCC)))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev, win, cx| {
                on_bg(this, UrlDialogAction::Cancel, win, cx);
            }),
        )
        .child(
            div()
                .id("url-dialog-card")
                .w(card_w)
                .max_h(px(640.0))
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
                                .child("Abrir URL o Buscar"),
                        )
                        .child(
                            div()
                                .id("url-dialog-close")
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
                                        on_close(this, UrlDialogAction::Cancel, win, cx);
                                    }),
                                )
                                .child(lucide_icon(LucideIcon::X, 14.0, t.text)),
                        ),
                )
                .child(tabs)
                .child(body),
        )
        .into_any_element()
}

fn mode_tab_btn<V: 'static>(
    id: &'static str,
    label: &str,
    active: bool,
    mode: UrlDialogMode,
    t: &Theme,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, UrlDialogAction, &mut Window, &mut Context<V>) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_3()
        .py_1p5()
        .rounded_sm()
        .cursor_pointer()
        .bg(rgb(if active { t.bg_selected } else { t.bg_button }))
        .hover(|s| s.bg(rgb(t.bg_hover)))
        .border_1()
        .border_color(rgb(if active { t.accent } else { t.line_separator }))
        .text_xs()
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .text_color(rgb(if active { t.accent } else { t.text }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev, win, cx| {
                on_action(this, UrlDialogAction::SwitchMode(mode), win, cx);
            }),
        )
        .child(label.to_string())
        .into_any_element()
}

fn render_url_tab<V: 'static>(
    state: &UrlDialogState,
    ready_urls: &HashSet<&str>,
    t: &Theme,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, UrlDialogAction, &mut Window, &mut Context<V>) + 'static + Clone,
) -> AnyElement {
    let trimmed = state.input.trim();
    let is_temp_ready = !trimmed.is_empty() && ready_urls.contains(trimmed);
    let submit_val = trimmed.to_string();
    let temp_val = trimmed.to_string();
    let on_sub = on_action.clone();
    let on_temp = on_action;

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_2p5()
        .child(
            div()
                .w_full()
                .px_3()
                .py_2()
                .rounded_sm()
                .bg(rgb(t.bg_root))
                .border_1()
                .border_color(rgb(t.accent))
                .text_xs()
                .text_color(rgb(if state.input.is_empty() {
                    t.text_secondary
                } else {
                    t.text
                }))
                .child(if state.input.is_empty() {
                    "Pegá una URL de YouTube, Twitch, Kick o enlace directo (Ctrl+V)…".to_string()
                } else {
                    state.input.clone()
                }),
        )
        .child(if is_temp_ready {
            div()
                .w_full()
                .p_2p5()
                .rounded_sm()
                .bg(rgba(with_alpha(t.accent, 0x22)))
                .border_1()
                .border_color(rgb(t.accent))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div().text_xs().text_color(rgb(t.accent)).child(
                        "Ya existe una descarga temporal completa de este video en la sesión.",
                    ),
                )
                .child(
                    div()
                        .id("url-play-existing-temp")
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
                                on_temp(
                                    this,
                                    UrlDialogAction::PlayTempUrl(temp_val.clone()),
                                    win,
                                    cx,
                                );
                            }),
                        )
                        .child("Reproducir temporal"),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        })
        .child(
            div().flex().flex_row().justify_end().child(
                div()
                    .id("url-submit-btn")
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
                            if !submit_val.is_empty() {
                                on_sub(this, UrlDialogAction::Submit(submit_val.clone()), win, cx);
                            }
                        }),
                    )
                    .child("Abrir URL"),
            ),
        )
        .into_any_element()
}

fn render_search_tab<V: 'static>(
    state: &UrlDialogState,
    yt_search: &YtSearchManager,
    ready_urls: &HashSet<&str>,
    t: &Theme,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, UrlDialogAction, &mut Window, &mut Context<V>) + 'static + Clone,
) -> AnyElement {
    let mut plat_row = div().w_full().flex().flex_row().gap_1p5();
    for p in SearchPlatform::ALL {
        let active = state.search_platform == p;
        let on_p = on_action.clone();
        plat_row = plat_row.child(
            div()
                .id(("search-plat", p as usize))
                .px_2p5()
                .py_1()
                .rounded_sm()
                .cursor_pointer()
                .bg(rgb(if active { t.bg_selected } else { t.bg_button }))
                .hover(|s| s.bg(rgb(t.bg_hover)))
                .border_1()
                .border_color(rgb(if active { t.accent } else { t.line_separator }))
                .text_xs()
                .text_color(rgb(if active { t.accent } else { t.text }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        on_p(this, UrlDialogAction::SetSearchPlatform(p), win, cx);
                    }),
                )
                .child(p.label()),
        );
    }

    let q_val = state.input.trim().to_string();
    let on_go = on_action.clone();
    let search_bar = div()
        .w_full()
        .flex()
        .flex_row()
        .gap_2()
        .child(
            div()
                .flex_1()
                .px_3()
                .py_1p5()
                .rounded_sm()
                .bg(rgb(t.bg_root))
                .border_1()
                .border_color(rgb(t.accent))
                .text_xs()
                .text_color(rgb(if state.input.is_empty() {
                    t.text_secondary
                } else {
                    t.text
                }))
                .child(if state.input.is_empty() {
                    state.search_platform.placeholder().to_string()
                } else {
                    state.input.clone()
                }),
        )
        .child(
            div()
                .id("search-submit-btn")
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
                        on_go(this, UrlDialogAction::Search(q_val.clone()), win, cx);
                    }),
                )
                .child("Buscar"),
        );

    let game_filter_bar = if state.search_platform.supports_game_filter() {
        let mut row = div()
            .w_full()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_1();
        row = row.child(
            div()
                .text_xs()
                .text_color(rgb(t.text_secondary))
                .mr_1()
                .child("Juego / categoría:"),
        );
        for (idx, &(value, label)) in GAME_FILTER_PRESETS.iter().enumerate() {
            let active = state.search_game_filter.eq_ignore_ascii_case(value);
            let on_gf = on_action.clone();
            let val_owned = value.to_string();
            row = row.child(
                div()
                    .id(("search-game-chip", idx))
                    .px_2()
                    .py_0p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .bg(rgb(if active { t.bg_selected } else { t.bg_button }))
                    .hover(|s| s.bg(rgb(t.bg_hover)))
                    .border_1()
                    .border_color(rgb(if active { t.accent } else { t.line_separator }))
                    .text_xs()
                    .text_color(rgb(if active { t.accent } else { t.text }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            on_gf(
                                this,
                                UrlDialogAction::SetGameFilter(val_owned.clone()),
                                win,
                                cx,
                            );
                        }),
                    )
                    .child(label),
            );
        }
        row.into_any_element()
    } else {
        div().into_any_element()
    };

    let list_h = if state.search_platform.supports_game_filter() {
        px(300.0)
    } else {
        px(330.0)
    };

    let mut list_box = div()
        .id("search-results-scroll")
        .w_full()
        .h(list_h)
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1p5();

    if state.search_loading {
        list_box = list_box.child(
            div()
                .p_4()
                .text_xs()
                .text_color(rgb(t.text_secondary))
                .child(if state.input.trim().is_empty() {
                    match state.search_platform {
                        SearchPlatform::YouTube => {
                            "Cargando recomendaciones de YouTube…".to_string()
                        }
                        SearchPlatform::Twitch => "Cargando canales en vivo de Twitch…".to_string(),
                        SearchPlatform::Kick => "Cargando canales en vivo de Kick…".to_string(),
                    }
                } else {
                    format!("Buscando en {}…", state.search_platform.label())
                }),
        );
    } else if let Some(ref err) = state.search_error {
        list_box = list_box.child(
            div()
                .p_3()
                .rounded_sm()
                .bg(rgba(with_alpha(t.error, 0x22)))
                .text_xs()
                .text_color(rgb(t.error))
                .child(err.clone()),
        );
    } else {
        for (idx, item) in state.search_results.iter().enumerate() {
            let is_temp = ready_urls.contains(item.url.as_str());
            let play_url = item.url.clone();
            let q_url = item.url.clone();
            let q_title = item.title.clone();
            let on_play = on_action.clone();
            let on_queue = on_action.clone();
            let thumb_opt = yt_search.thumb_for(&item.id).or(item.thumb_path.as_ref());

            let mut meta_parts = Vec::new();
            if item.is_followed {
                meta_parts.push("★ Seguido".to_string());
            }
            if !item.channel.is_empty() {
                meta_parts.push(item.channel.clone());
            }
            if !item.category.is_empty() {
                meta_parts.push(item.category.clone());
            }
            if !item.duration_label.is_empty() {
                meta_parts.push(item.duration_label.clone());
            }
            if is_temp {
                meta_parts.push("Temporal listo".to_string());
            }

            list_box = list_box.child(
                div()
                    .id(("sr-item", idx))
                    .w_full()
                    .p_2()
                    .rounded_sm()
                    .bg(rgb(t.bg_option))
                    .hover(|s| s.bg(rgb(t.bg_option_hover)))
                    .border_1()
                    .border_color(rgb(if is_temp || item.is_followed {
                        t.accent
                    } else {
                        t.line_separator
                    }))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2p5()
                    .child(if let Some(tp) = thumb_opt {
                        img(tp.clone())
                            .w(px(88.0))
                            .h(px(50.0))
                            .rounded_sm()
                            .object_fit(ObjectFit::Cover)
                            .into_any_element()
                    } else {
                        div()
                            .w(px(88.0))
                            .h(px(50.0))
                            .rounded_sm()
                            .bg(rgb(t.bg_root))
                            .into_any_element()
                    })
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
                                    .when(item.is_live, |d| {
                                        d.child(
                                            div()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded_sm()
                                                .bg(rgba(0xfacc1533))
                                                .border_1()
                                                .border_color(rgb(0xfacc15))
                                                .text_xs()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(rgb(0xfacc15))
                                                .child("EN VIVO"),
                                        )
                                    })
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(t.text))
                                            .truncate()
                                            .child(item.title.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(if item.is_followed {
                                        t.accent
                                    } else {
                                        t.text_secondary
                                    }))
                                    .truncate()
                                    .child(meta_parts.join(" · ")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child(
                                div()
                                    .id(("sr-play", idx))
                                    .px_2p5()
                                    .py_1()
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .bg(rgb(t.bg_play))
                                    .hover(|s| s.bg(rgb(t.bg_play_hover)))
                                    .text_xs()
                                    .text_color(rgb(t.text))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, win, cx| {
                                            on_play(
                                                this,
                                                UrlDialogAction::PlayNow(play_url.clone()),
                                                win,
                                                cx,
                                            );
                                        }),
                                    )
                                    .child(if is_temp { "Ver Temp" } else { "Ver" }),
                            )
                            .child(
                                div()
                                    .id(("sr-queue", idx))
                                    .px_2()
                                    .py_1()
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
                                            on_queue(
                                                this,
                                                UrlDialogAction::QueueInPlaylist {
                                                    url: q_url.clone(),
                                                    title: Some(q_title.clone()),
                                                },
                                                win,
                                                cx,
                                            );
                                        }),
                                    )
                                    .child("+Lista"),
                            ),
                    ),
            );
        }
    }

    let on_prev = on_action.clone();
    let on_next = on_action;
    let cur_p = state.search_page;
    let has_next = state.search_has_next;
    let footer = div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_xs()
                .text_color(rgb(t.text_secondary))
                .child(format!("Página {cur_p}")),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_1p5()
                .child(
                    div()
                        .id("search-prev-page")
                        .px_2p5()
                        .py_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(rgb(t.bg_button))
                        .hover(|s| s.bg(rgb(t.bg_hover)))
                        .text_xs()
                        .text_color(rgb(if cur_p > 1 { t.text } else { t.text_secondary }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                if cur_p > 1 {
                                    on_prev(this, UrlDialogAction::SearchPage(cur_p - 1), win, cx);
                                }
                            }),
                        )
                        .child("Anterior"),
                )
                .child(
                    div()
                        .id("search-next-page")
                        .px_2p5()
                        .py_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(rgb(t.bg_button))
                        .hover(|s| s.bg(rgb(t.bg_hover)))
                        .text_xs()
                        .text_color(rgb(if has_next { t.text } else { t.text_secondary }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                if has_next {
                                    on_next(this, UrlDialogAction::SearchPage(cur_p + 1), win, cx);
                                }
                            }),
                        )
                        .child("Siguiente"),
                ),
        );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_2()
        .child(plat_row)
        .child(search_bar)
        .child(game_filter_bar)
        .child(list_box)
        .child(footer)
        .into_any_element()
}

fn render_temp_downloads_tab<V: 'static>(
    temp_ready: &[TempReadyEntry],
    t: &Theme,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, UrlDialogAction, &mut Window, &mut Context<V>) + 'static + Clone,
) -> AnyElement {
    let mut list = div()
        .id("temp-ready-list")
        .w_full()
        .h(px(340.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1p5();

    if temp_ready.is_empty() {
        list = list.child(
            div()
                .p_4()
                .rounded_sm()
                .bg(rgb(t.bg_option))
                .text_xs()
                .text_color(rgb(t.text_secondary))
                .child("Todavía no hay videos descargados temporalmente en esta sesión."),
        );
    } else {
        for (idx, item) in temp_ready.iter().enumerate() {
            let play_url = item.url.clone();
            let on_play = on_action.clone();
            list = list.child(
                div()
                    .id(("temp-ready-item", idx))
                    .w_full()
                    .p_2p5()
                    .rounded_sm()
                    .bg(rgb(t.bg_option))
                    .hover(|s| s.bg(rgb(t.bg_option_hover)))
                    .border_1()
                    .border_color(rgb(t.line_separator))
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
                            .child(div().text_xs().text_color(rgb(t.text_secondary)).child(
                                format!("{} · {} · Listo (100%)", item.quality, item.size_label),
                            )),
                    )
                    .child(
                        div()
                            .id(("temp-ready-play", idx))
                            .px_3()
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
                                    on_play(
                                        this,
                                        UrlDialogAction::PlayTempUrl(play_url.clone()),
                                        win,
                                        cx,
                                    );
                                }),
                            )
                            .child("Reproducir"),
                    ),
            );
        }
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_xs()
                .text_color(rgb(t.text_secondary))
                .child("Videos temporales completos de esta sesión (se borran al cerrar Kynex):"),
        )
        .child(list)
        .into_any_element()
}
