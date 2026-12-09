use crate::config::{CookieBrowser, DecodeMode};
use crate::mpv_engine::TrackInfo;
use crate::palette::Theme;
use gpui::{AnyElement, Context, MouseButton, Window, div, prelude::*, px, rgb};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ContextSubmenu {
    Audio,
    Subtitles,
    DecodeMode,
    CookieBrowser,
    Theme,
}

#[derive(Clone, Debug)]
pub struct PlaylistContextTarget {
    pub index: usize,
    pub title: String,
    pub in_library: bool,
}

pub enum ContextMenuAction {
    OpenFile,
    OpenUrl,
    TogglePlaylist,
    ToggleLiveChat,
    OpenHistoryLibrary,
    OpenShortcuts,
    ToggleFullscreen,
    SelectAudioTrack(Option<i64>, String),
    AddSubtitleFile,
    SelectSubtitleTrack(Option<i64>, String),
    SelectDecodeMode(DecodeMode),
    SelectCookieBrowser(CookieBrowser),
    UpdateYtDlp,
    SelectTheme(String),
    OpenThemeEditor,
    PlaylistPlayIndex(usize),
    PlaylistToggleLibrary(usize),
    PlaylistRemoveIndex(usize),
    PlaylistClearAll,
}

pub struct ContextMenuProps<'a> {
    pub x: f32,
    pub y: f32,
    pub win_width: f32,
    pub win_height: f32,
    pub has_media: bool,
    pub is_fullscreen: bool,
    pub can_show_live_chat: bool,
    pub live_chat_open: bool,
    pub playlist_target: Option<PlaylistContextTarget>,
    pub active_submenu: Option<ContextSubmenu>,
    pub tracks: &'a [TrackInfo],
    pub themes: &'a [Theme],
    pub active_theme_id: &'a str,
    pub active_decode_mode: DecodeMode,
    pub active_cookie_browser: CookieBrowser,
    pub theme: &'a Theme,
}

pub fn render_context_menu<V: 'static>(
    props: ContextMenuProps<'_>,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, ContextMenuAction, &mut Window, &mut Context<V>) + Clone + 'static,
    on_hover_submenu: impl Fn(&mut V, Option<ContextSubmenu>, &mut Context<V>) + Clone + 'static,
    on_preview_theme: impl Fn(&mut V, Option<String>, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let t = props.theme;
    let menu_w: f32 = 232.0;
    let margin: f32 = 8.0;
    let bottom_safe: f32 = if props.has_media { 84.0 } else { 12.0 };
    let max_bottom: f32 = (props.win_height - bottom_safe).max(margin + 120.0);
    let max_menu_h: f32 = (max_bottom - margin).max(120.0);

    let extra_pl_h: f32 = if props.playlist_target.is_some() {
        146.0
    } else {
        0.0
    };
    let media_rows_h: f32 = if props.has_media { 62.0 } else { 0.0 };
    let chat_row_h: f32 = if props.can_show_live_chat { 28.0 } else { 0.0 };
    let est_h: f32 = 340.0 + media_rows_h + chat_row_h + extra_pl_h;
    let eff_h: f32 = est_h.min(max_menu_h);

    let clamped_x = props
        .x
        .clamp(margin, (props.win_width - menu_w - margin).max(margin));
    let clamped_y = if props.y + eff_h <= max_bottom {
        props.y.max(margin)
    } else if props.y - eff_h >= margin {
        props.y - eff_h
    } else {
        (max_bottom - eff_h).max(margin)
    };

    let row_hover_bg = t.bg_option_hover;

    let mut main_menu = div()
        .id("ctx-menu-main")
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_this, _ev, _win, cx| {
                cx.stop_propagation();
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|_this, _ev, _win, cx| {
                cx.stop_propagation();
            }),
        )
        .absolute()
        .left(px(clamped_x))
        .top(px(clamped_y))
        .w(px(menu_w))
        .max_h(px(max_menu_h))
        .overflow_y_scroll()
        .p_1p5()
        .flex()
        .flex_col()
        .gap_0p5()
        .bg(rgb(t.bg_panel))
        .border_1()
        .border_color(rgb(t.line_menu))
        .rounded_md()
        .text_xs()
        .text_color(rgb(t.text));

    if let Some(ref pl_item) = props.playlist_target {
        let idx = pl_item.index;
        let short_title: String = if pl_item.title.chars().count() > 26 {
            let mut s: String = pl_item.title.chars().take(25).collect();
            s.push('…');
            s
        } else {
            pl_item.title.clone()
        };

        main_menu = main_menu.child(
            div()
                .px_2p5()
                .py_1()
                .text_xs()
                .text_color(rgb(t.text_secondary))
                .child(short_title),
        );

        {
            let on_action = on_action.clone();
            let on_hover = on_hover_submenu.clone();
            main_menu = main_menu.child(
                div()
                    .id("ctx-pl-play")
                    .px_2p5()
                    .py_1p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(row_hover_bg)))
                    .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                        if *hovered {
                            on_hover(this, None, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            on_action(this, ContextMenuAction::PlaylistPlayIndex(idx), win, cx);
                        }),
                    )
                    .child("▶ Reproducir ahora"),
            );
        }

        {
            let on_action = on_action.clone();
            let on_hover = on_hover_submenu.clone();
            let lib_label = if pl_item.in_library {
                "★ Quitar de Biblioteca"
            } else {
                "☆ Guardar en Biblioteca"
            };
            main_menu = main_menu.child(
                div()
                    .id("ctx-pl-lib")
                    .px_2p5()
                    .py_1p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(row_hover_bg)))
                    .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                        if *hovered {
                            on_hover(this, None, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            on_action(this, ContextMenuAction::PlaylistToggleLibrary(idx), win, cx);
                        }),
                    )
                    .child(lib_label),
            );
        }

        {
            let on_action = on_action.clone();
            let on_hover = on_hover_submenu.clone();
            main_menu = main_menu.child(
                div()
                    .id("ctx-pl-remove")
                    .px_2p5()
                    .py_1p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(row_hover_bg)))
                    .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                        if *hovered {
                            on_hover(this, None, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            on_action(this, ContextMenuAction::PlaylistRemoveIndex(idx), win, cx);
                        }),
                    )
                    .child("✕ Quitar de la lista"),
            );
        }

        {
            let on_action = on_action.clone();
            let on_hover = on_hover_submenu.clone();
            main_menu = main_menu.child(
                div()
                    .id("ctx-pl-clear")
                    .px_2p5()
                    .py_1p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(row_hover_bg)))
                    .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                        if *hovered {
                            on_hover(this, None, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            on_action(this, ContextMenuAction::PlaylistClearAll, win, cx);
                        }),
                    )
                    .child("Limpiar lista"),
            );
        }

        main_menu = main_menu.child(div().h(px(1.0)).my_1().bg(rgb(t.line_menu)));
    }

    // Abrir archivo...
    {
        let on_action = on_action.clone();
        let on_hover = on_hover_submenu.clone();
        main_menu = main_menu.child(
            div()
                .id("ctx-open-file")
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(row_hover_bg)))
                .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                    if *hovered {
                        on_hover(this, None, cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        on_action(this, ContextMenuAction::OpenFile, win, cx);
                    }),
                )
                .child("Abrir archivo…"),
        );
    }

    // Abrir URL...
    {
        let on_action = on_action.clone();
        let on_hover = on_hover_submenu.clone();
        main_menu = main_menu.child(
            div()
                .id("ctx-open-url")
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .hover(move |s| s.bg(rgb(row_hover_bg)))
                .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                    if *hovered {
                        on_hover(this, None, cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        on_action(this, ContextMenuAction::OpenUrl, win, cx);
                    }),
                )
                .child("Abrir URL…")
                .child(div().text_color(rgb(t.text_secondary)).child("Ctrl+U")),
        );
    }

    // Lista de reproducción
    {
        let on_action = on_action.clone();
        let on_hover = on_hover_submenu.clone();
        main_menu = main_menu.child(
            div()
                .id("ctx-playlist")
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .hover(move |s| s.bg(rgb(row_hover_bg)))
                .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                    if *hovered {
                        on_hover(this, None, cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        cx.stop_propagation();
                        on_action(this, ContextMenuAction::TogglePlaylist, win, cx);
                    }),
                )
                .child("Lista de reproducción")
                .child(div().text_color(rgb(t.text_secondary)).child("L")),
        );
    }

    if props.can_show_live_chat {
        let on_action = on_action.clone();
        let on_hover = on_hover_submenu.clone();
        let chat_label = if props.live_chat_open {
            "Ocultar chat en vivo"
        } else {
            "Mostrar chat en vivo"
        };
        main_menu = main_menu.child(
            div()
                .id("ctx-live-chat")
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .hover(move |s| s.bg(rgb(row_hover_bg)))
                .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                    if *hovered {
                        on_hover(this, None, cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        on_action(this, ContextMenuAction::ToggleLiveChat, win, cx);
                    }),
                )
                .child(chat_label),
        );
    }

    if props.has_media {
        main_menu = main_menu.child(div().h(px(1.0)).my_1().bg(rgb(t.line_separator)));

        // Audio >
        {
            let on_hover = on_hover_submenu.clone();
            let on_click_sub = on_hover_submenu.clone();
            let is_active = props.active_submenu == Some(ContextSubmenu::Audio);
            main_menu = main_menu.child(
                div()
                    .id("ctx-sub-audio")
                    .px_2p5()
                    .py_1p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .bg(if is_active {
                        rgb(t.bg_selected)
                    } else {
                        rgb(t.bg_panel)
                    })
                    .hover(move |s| s.bg(rgb(row_hover_bg)))
                    .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                        if *hovered {
                            on_hover(this, Some(ContextSubmenu::Audio), cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            on_click_sub(this, Some(ContextSubmenu::Audio), cx);
                        }),
                    )
                    .child("Audio")
                    .child(div().text_color(rgb(t.text_secondary)).child("▸")),
            );
        }

        // Subtítulos >
        {
            let on_hover = on_hover_submenu.clone();
            let on_click_sub = on_hover_submenu.clone();
            let is_active = props.active_submenu == Some(ContextSubmenu::Subtitles);
            main_menu = main_menu.child(
                div()
                    .id("ctx-sub-subs")
                    .px_2p5()
                    .py_1p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .bg(if is_active {
                        rgb(t.bg_selected)
                    } else {
                        rgb(t.bg_panel)
                    })
                    .hover(move |s| s.bg(rgb(row_hover_bg)))
                    .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                        if *hovered {
                            on_hover(this, Some(ContextSubmenu::Subtitles), cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            on_click_sub(this, Some(ContextSubmenu::Subtitles), cx);
                        }),
                    )
                    .child("Subtítulos")
                    .child(div().text_color(rgb(t.text_secondary)).child("▸")),
            );
        }
    }

    main_menu = main_menu.child(div().h(px(1.0)).my_1().bg(rgb(t.line_separator)));

    // Historial y biblioteca
    {
        let on_action = on_action.clone();
        let on_hover = on_hover_submenu.clone();
        main_menu = main_menu.child(
            div()
                .id("ctx-history-library")
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(row_hover_bg)))
                .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                    if *hovered {
                        on_hover(this, None, cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        on_action(this, ContextMenuAction::OpenHistoryLibrary, win, cx);
                    }),
                )
                .child("Historial y biblioteca"),
        );
    }

    // Decodificación y códec >
    {
        let on_hover = on_hover_submenu.clone();
        let on_click_sub = on_hover_submenu.clone();
        let is_active = props.active_submenu == Some(ContextSubmenu::DecodeMode);
        main_menu = main_menu.child(
            div()
                .id("ctx-sub-decode-mode")
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .bg(if is_active {
                    rgb(t.bg_selected)
                } else {
                    rgb(t.bg_panel)
                })
                .hover(move |s| s.bg(rgb(row_hover_bg)))
                .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                    if *hovered {
                        on_hover(this, Some(ContextSubmenu::DecodeMode), cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        on_click_sub(this, Some(ContextSubmenu::DecodeMode), cx);
                    }),
                )
                .child("Decodificación y códec")
                .child(div().text_color(rgb(t.text_secondary)).child("▸")),
        );
    }

    // Cookies de navegador >
    {
        let on_hover = on_hover_submenu.clone();
        let on_click_sub = on_hover_submenu.clone();
        let is_active = props.active_submenu == Some(ContextSubmenu::CookieBrowser);
        main_menu = main_menu.child(
            div()
                .id("ctx-sub-cookie-browser")
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .bg(if is_active {
                    rgb(t.bg_selected)
                } else {
                    rgb(t.bg_panel)
                })
                .hover(move |s| s.bg(rgb(row_hover_bg)))
                .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                    if *hovered {
                        on_hover(this, Some(ContextSubmenu::CookieBrowser), cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        on_click_sub(this, Some(ContextSubmenu::CookieBrowser), cx);
                    }),
                )
                .child("Cookies de navegador")
                .child(div().text_color(rgb(t.text_secondary)).child("▸")),
        );
    }

    // Comprobar / actualizar yt-dlp
    {
        let on_action = on_action.clone();
        let on_hover = on_hover_submenu.clone();
        main_menu = main_menu.child(
            div()
                .id("ctx-update-ytdlp")
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(row_hover_bg)))
                .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                    if *hovered {
                        on_hover(this, None, cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        cx.stop_propagation();
                        on_action(this, ContextMenuAction::UpdateYtDlp, win, cx);
                    }),
                )
                .child("Actualizar yt-dlp"),
        );
    }

    // Tema >
    {
        let on_hover = on_hover_submenu.clone();
        let on_click_sub = on_hover_submenu.clone();
        let is_active = props.active_submenu == Some(ContextSubmenu::Theme);
        main_menu = main_menu.child(
            div()
                .id("ctx-sub-theme")
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .bg(if is_active {
                    rgb(t.bg_selected)
                } else {
                    rgb(t.bg_panel)
                })
                .hover(move |s| s.bg(rgb(row_hover_bg)))
                .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                    if *hovered {
                        on_hover(this, Some(ContextSubmenu::Theme), cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        on_click_sub(this, Some(ContextSubmenu::Theme), cx);
                    }),
                )
                .child("Tema")
                .child(div().text_color(rgb(t.text_secondary)).child("▸")),
        );
    }

    // Personalizar apariencia... (único acceso unificado)
    {
        let on_action = on_action.clone();
        let on_hover = on_hover_submenu.clone();
        main_menu = main_menu.child(
            div()
                .id("ctx-theme-editor")
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .text_color(rgb(t.accent))
                .hover(move |s| s.bg(rgb(row_hover_bg)))
                .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                    if *hovered {
                        on_hover(this, None, cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        on_action(this, ContextMenuAction::OpenThemeEditor, win, cx);
                    }),
                )
                .child("Personalizar apariencia…"),
        );
    }

    // Atajos de teclado
    {
        let on_action = on_action.clone();
        let on_hover = on_hover_submenu.clone();
        main_menu = main_menu.child(
            div()
                .id("ctx-shortcuts")
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .hover(move |s| s.bg(rgb(row_hover_bg)))
                .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                    if *hovered {
                        on_hover(this, None, cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        on_action(this, ContextMenuAction::OpenShortcuts, win, cx);
                    }),
                )
                .child("Atajos de teclado")
                .child(div().text_color(rgb(t.text_secondary)).child("?")),
        );
    }

    // Pantalla completa
    {
        let on_action = on_action.clone();
        let on_hover = on_hover_submenu.clone();
        let fs_label = if props.is_fullscreen {
            "Salir de pantalla completa"
        } else {
            "Pantalla completa"
        };
        main_menu = main_menu.child(
            div()
                .id("ctx-fullscreen")
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .hover(move |s| s.bg(rgb(row_hover_bg)))
                .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                    if *hovered {
                        on_hover(this, None, cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        on_action(this, ContextMenuAction::ToggleFullscreen, win, cx);
                    }),
                )
                .child(fs_label)
                .child(div().text_color(rgb(t.text_secondary)).child("F")),
        );
    }

    let mut wrapper = div().absolute().inset_0().child(main_menu);

    if let Some(sub) = props.active_submenu {
        let sub_w: f32 = if matches!(
            sub,
            ContextSubmenu::DecodeMode | ContextSubmenu::CookieBrowser
        ) {
            310.0
        } else {
            232.0
        };
        let sub_x = if clamped_x + menu_w + 4.0 + sub_w <= props.win_width - margin {
            clamped_x + menu_w + 4.0
        } else {
            (clamped_x - sub_w - 4.0).max(margin)
        };
        let est_sub_h: f32 = match sub {
            ContextSubmenu::Audio => {
                let cnt = props
                    .tracks
                    .iter()
                    .filter(|tr| tr.track_type == "audio")
                    .count();
                ((cnt + 1) as f32 * 28.0 + 16.0).max(80.0)
            }
            ContextSubmenu::Subtitles => {
                let cnt = props
                    .tracks
                    .iter()
                    .filter(|tr| tr.track_type == "sub")
                    .count();
                ((cnt + 2) as f32 * 28.0 + 16.0).max(100.0)
            }
            ContextSubmenu::DecodeMode => 4.0 * 64.0 + 36.0,
            ContextSubmenu::CookieBrowser => 8.0 * 48.0 + 36.0,
            ContextSubmenu::Theme => (props.themes.len() as f32 * 28.0 + 16.0).max(80.0),
        };
        let eff_sub_h = est_sub_h.min(max_menu_h);
        let sub_y = if clamped_y + eff_sub_h <= max_bottom {
            clamped_y.max(margin)
        } else {
            let anchor_bottom = (clamped_y + eff_h).min(max_bottom);
            (anchor_bottom - eff_sub_h).clamp(margin, (max_bottom - eff_sub_h).max(margin))
        };

        let mut sub_panel = div()
            .id("ctx-submenu-panel")
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _ev, _win, cx| {
                    cx.stop_propagation();
                }),
            )
            .absolute()
            .left(px(sub_x))
            .top(px(sub_y))
            .w(px(sub_w))
            .max_h(px(max_menu_h))
            .overflow_y_scroll()
            .p_1p5()
            .flex()
            .flex_col()
            .gap_0p5()
            .bg(rgb(t.bg_panel))
            .border_1()
            .border_color(rgb(t.line_menu))
            .rounded_md()
            .text_xs()
            .text_color(rgb(t.text));

        match sub {
            ContextSubmenu::Audio => {
                let audio_tracks: Vec<(usize, &TrackInfo)> = props
                    .tracks
                    .iter()
                    .filter(|tr| tr.track_type == "audio")
                    .enumerate()
                    .collect();
                let any_audio = audio_tracks.iter().any(|(_, tr)| tr.selected);

                {
                    let on_action = on_action.clone();
                    sub_panel = sub_panel.child(
                        div()
                            .id("ctx-audio-off")
                            .px_2p5()
                            .py_1p5()
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(if !any_audio {
                                rgb(t.bg_selected)
                            } else {
                                rgb(t.bg_panel)
                            })
                            .hover(move |s| s.bg(rgb(row_hover_bg)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    on_action(
                                        this,
                                        ContextMenuAction::SelectAudioTrack(
                                            None,
                                            "Deshabilitado".to_string(),
                                        ),
                                        win,
                                        cx,
                                    );
                                }),
                            )
                            .child(if !any_audio {
                                "• Deshabilitar"
                            } else {
                                "  Deshabilitar"
                            }),
                    );
                }

                if audio_tracks.is_empty() {
                    sub_panel = sub_panel.child(
                        div()
                            .px_2p5()
                            .py_1p5()
                            .text_color(rgb(t.text_secondary))
                            .child("Sin pistas de audio"),
                    );
                } else {
                    for (idx, tr) in audio_tracks {
                        let label = tr.display_label(idx + 1);
                        let display = if tr.selected {
                            format!("• {label}")
                        } else {
                            format!("  {label}")
                        };
                        let tid = tr.id;
                        let selected = tr.selected;
                        let on_action = on_action.clone();
                        sub_panel = sub_panel.child(
                            div()
                                .id(("ctx-audio-track", tid as u64))
                                .px_2p5()
                                .py_1p5()
                                .rounded_sm()
                                .cursor_pointer()
                                .bg(if selected {
                                    rgb(t.bg_selected)
                                } else {
                                    rgb(t.bg_panel)
                                })
                                .hover(move |s| s.bg(rgb(row_hover_bg)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        on_action(
                                            this,
                                            ContextMenuAction::SelectAudioTrack(
                                                Some(tid),
                                                label.clone(),
                                            ),
                                            win,
                                            cx,
                                        );
                                    }),
                                )
                                .child(display),
                        );
                    }
                }
            }
            ContextSubmenu::Subtitles => {
                let sub_tracks: Vec<(usize, &TrackInfo)> = props
                    .tracks
                    .iter()
                    .filter(|tr| tr.track_type == "sub")
                    .enumerate()
                    .collect();
                let any_sub = sub_tracks.iter().any(|(_, tr)| tr.selected);

                {
                    let on_action = on_action.clone();
                    let add_hover_bg = t.bg_add_sub_hover;
                    sub_panel = sub_panel.child(
                        div()
                            .id("ctx-sub-add-file")
                            .px_2p5()
                            .py_1p5()
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(rgb(t.bg_add_sub))
                            .hover(move |s| s.bg(rgb(add_hover_bg)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    on_action(this, ContextMenuAction::AddSubtitleFile, win, cx);
                                }),
                            )
                            .child("+ Añadir archivo…"),
                    );
                }

                sub_panel = sub_panel.child(div().h(px(1.0)).my_1().bg(rgb(t.line_separator)));

                {
                    let on_action = on_action.clone();
                    sub_panel = sub_panel.child(
                        div()
                            .id("ctx-sub-off")
                            .px_2p5()
                            .py_1p5()
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(if !any_sub {
                                rgb(t.bg_selected)
                            } else {
                                rgb(t.bg_panel)
                            })
                            .hover(move |s| s.bg(rgb(row_hover_bg)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    on_action(
                                        this,
                                        ContextMenuAction::SelectSubtitleTrack(
                                            None,
                                            "Deshabilitado".to_string(),
                                        ),
                                        win,
                                        cx,
                                    );
                                }),
                            )
                            .child(if !any_sub {
                                "• Deshabilitar"
                            } else {
                                "  Deshabilitar"
                            }),
                    );
                }

                if sub_tracks.is_empty() {
                    sub_panel = sub_panel.child(
                        div()
                            .px_2p5()
                            .py_1p5()
                            .text_color(rgb(t.text_secondary))
                            .child("Sin subtítulos integrados"),
                    );
                } else {
                    for (idx, tr) in sub_tracks {
                        let label = tr.display_label(idx + 1);
                        let display = if tr.selected {
                            format!("• {label}")
                        } else {
                            format!("  {label}")
                        };
                        let tid = tr.id;
                        let selected = tr.selected;
                        let on_action = on_action.clone();
                        sub_panel = sub_panel.child(
                            div()
                                .id(("ctx-sub-track", tid as u64))
                                .px_2p5()
                                .py_1p5()
                                .rounded_sm()
                                .cursor_pointer()
                                .bg(if selected {
                                    rgb(t.bg_selected)
                                } else {
                                    rgb(t.bg_panel)
                                })
                                .hover(move |s| s.bg(rgb(row_hover_bg)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        on_action(
                                            this,
                                            ContextMenuAction::SelectSubtitleTrack(
                                                Some(tid),
                                                label.clone(),
                                            ),
                                            win,
                                            cx,
                                        );
                                    }),
                                )
                                .child(display),
                        );
                    }
                }
            }
            ContextSubmenu::DecodeMode => {
                sub_panel = sub_panel.child(
                    div()
                        .px_2p5()
                        .py_1()
                        .text_xs()
                        .text_color(rgb(t.text_secondary))
                        .child("Elige según tu placa de video o CPU"),
                );
                for (idx, mode) in DecodeMode::all().iter().copied().enumerate() {
                    let is_selected = mode == props.active_decode_mode;
                    let on_action = on_action.clone();
                    sub_panel = sub_panel.child(
                        div()
                            .id(("ctx-decode-mode", idx as u64))
                            .px_2p5()
                            .py_1p5()
                            .rounded_sm()
                            .cursor_pointer()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .bg(if is_selected {
                                rgb(t.bg_selected)
                            } else {
                                rgb(t.bg_panel)
                            })
                            .hover(move |s| s.bg(rgb(row_hover_bg)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    cx.stop_propagation();
                                    on_action(
                                        this,
                                        ContextMenuAction::SelectDecodeMode(mode),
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
                                    .child(mode.label())
                                    .when(is_selected, |el| {
                                        el.child(div().text_color(rgb(t.accent)).child("✓"))
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.text_secondary))
                                    .child(mode.description()),
                            ),
                    );
                }
            }
            ContextSubmenu::CookieBrowser => {
                sub_panel = sub_panel.child(
                    div()
                        .px_2p5()
                        .py_1()
                        .text_xs()
                        .text_color(rgb(t.text_secondary))
                        .child("Por defecto: Ninguno (sin cookies al iniciar)"),
                );
                for (idx, browser) in CookieBrowser::all().iter().copied().enumerate() {
                    let is_selected = browser == props.active_cookie_browser;
                    let on_action = on_action.clone();
                    sub_panel = sub_panel.child(
                        div()
                            .id(("ctx-cookie-browser", idx as u64))
                            .px_2p5()
                            .py_1p5()
                            .rounded_sm()
                            .cursor_pointer()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .bg(if is_selected {
                                rgb(t.bg_selected)
                            } else {
                                rgb(t.bg_panel)
                            })
                            .hover(move |s| s.bg(rgb(row_hover_bg)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    cx.stop_propagation();
                                    on_action(
                                        this,
                                        ContextMenuAction::SelectCookieBrowser(browser),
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
                                    .child(browser.label())
                                    .when(is_selected, |el| {
                                        el.child(div().text_color(rgb(t.accent)).child("✓"))
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.text_secondary))
                                    .child(browser.description()),
                            ),
                    );
                }
            }
            ContextSubmenu::Theme => {
                for (idx, theme_item) in props.themes.iter().enumerate() {
                    let tid = theme_item.id.to_string();
                    let tid_hover = tid.clone();
                    let theme_name = theme_item.name.to_string();
                    let is_selected = theme_item.id == props.active_theme_id;
                    let on_action = on_action.clone();
                    let on_preview = on_preview_theme.clone();

                    sub_panel = sub_panel.child(
                        div()
                            .id(("ctx-theme-item", idx as u64))
                            .px_2p5()
                            .py_1p5()
                            .rounded_sm()
                            .cursor_pointer()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .bg(if is_selected {
                                rgb(t.bg_selected)
                            } else {
                                rgb(t.bg_panel)
                            })
                            .hover(move |s| s.bg(rgb(row_hover_bg)))
                            .on_hover(cx.listener(move |this, hovered: &bool, _win, cx| {
                                if *hovered {
                                    on_preview(this, Some(tid_hover.clone()), cx);
                                } else {
                                    on_preview(this, None, cx);
                                }
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    on_action(
                                        this,
                                        ContextMenuAction::SelectTheme(tid.clone()),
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
                                    .gap_2()
                                    .child(
                                        div()
                                            .w(px(10.0))
                                            .h(px(10.0))
                                            .rounded_full()
                                            .bg(rgb(theme_item.accent)),
                                    )
                                    .child(theme_name),
                            )
                            .when(is_selected, |el| {
                                el.child(div().text_color(rgb(t.accent)).child("✓"))
                            }),
                    );
                }
            }
        }

        wrapper = wrapper.child(sub_panel);
    }

    wrapper.into_any_element()
}
