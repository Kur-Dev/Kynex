use crate::config::SubtitleStyleConfig;
use crate::font_manager;
use crate::mpv_engine::TrackInfo;
use crate::palette::Theme;
use crate::subtitle_presets;
use gpui::{AnyElement, Context, MouseButton, Window, div, prelude::*, px, rgb};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TracksMenuTab {
    Tracks,
    Style,
}

#[derive(Clone, Debug)]
pub enum TracksMenuAction {
    SelectTab(TracksMenuTab),
    AddSubtitleFile,
    SelectSubtitleTrack(Option<i64>, String),
    SelectAudioTrack(Option<i64>, String),
    AdjustSubDelay(f64),
    AdjustAudioDelay(f64),
    SetFontFamily(String),
    SetColorHex(String),
    ApplyOptimalContrast,
    AdjustFontSize(f64),
    ToggleBold,
    ToggleItalic,
    ToggleUnderline,
    CycleTextOpacity,
    CycleBorderSize,
    CycleShadowOffset,
    CycleBackOpacity,
    CycleWidth,
    ResetSubStyle,
}

pub struct TracksMenuProps<'a> {
    pub active_tab: TracksMenuTab,
    pub tracks: &'a [TrackInfo],
    pub sub_delay: f64,
    pub audio_delay: f64,
    pub sub_style: &'a SubtitleStyleConfig,
    pub sub_color_hex: &'a str,
    pub font_installing: bool,
    pub current_installing_font: Option<&'a str>,
    pub theme: &'a Theme,
}

pub fn render_tracks_menu<V: 'static>(
    props: TracksMenuProps<'_>,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, TracksMenuAction, &mut Window, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let theme = props.theme;

    let sub_tracks: Vec<(usize, &TrackInfo)> = props
        .tracks
        .iter()
        .filter(|t| t.track_type == "sub")
        .enumerate()
        .collect();
    let audio_tracks: Vec<(usize, &TrackInfo)> = props
        .tracks
        .iter()
        .filter(|t| t.track_type == "audio")
        .enumerate()
        .collect();
    let any_sub_selected = sub_tracks.iter().any(|(_, t)| t.selected);
    let any_audio_selected = audio_tracks.iter().any(|(_, t)| t.selected);

    let tabs_header = div()
        .flex()
        .flex_row()
        .gap_1()
        .pb_2()
        .border_b_1()
        .border_color(rgb(theme.line_separator))
        .child({
            let on_action = on_action.clone();
            div()
                .id("tab-tracks")
                .flex_1()
                .py_1()
                .rounded_sm()
                .cursor_pointer()
                .text_xs()
                .flex()
                .justify_center()
                .bg(if props.active_tab == TracksMenuTab::Tracks {
                    rgb(theme.bg_selected)
                } else {
                    rgb(theme.bg_option)
                })
                .text_color(if props.active_tab == TracksMenuTab::Tracks {
                    rgb(theme.accent)
                } else {
                    rgb(theme.text)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        cx.stop_propagation();
                        on_action(
                            this,
                            TracksMenuAction::SelectTab(TracksMenuTab::Tracks),
                            win,
                            cx,
                        );
                    }),
                )
                .child("Pistas y Sincronía")
        })
        .child({
            let on_action = on_action.clone();
            div()
                .id("tab-sub-style")
                .flex_1()
                .py_1()
                .rounded_sm()
                .cursor_pointer()
                .text_xs()
                .flex()
                .justify_center()
                .bg(if props.active_tab == TracksMenuTab::Style {
                    rgb(theme.bg_selected)
                } else {
                    rgb(theme.bg_option)
                })
                .text_color(if props.active_tab == TracksMenuTab::Style {
                    rgb(theme.accent)
                } else {
                    rgb(theme.text)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        cx.stop_propagation();
                        on_action(
                            this,
                            TracksMenuAction::SelectTab(TracksMenuTab::Style),
                            win,
                            cx,
                        );
                    }),
                )
                .child("Estilo Subtítulos")
        });

    let mut popup_menu = div()
        .id("tracks-popup-menu")
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_this, _ev, _win, cx| {
                cx.stop_propagation();
            }),
        )
        .absolute()
        .bottom(px(82.0))
        .right_4()
        .w(px(330.0))
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .bg(rgb(theme.bg_panel))
        .rounded_sm()
        .border_1()
        .border_color(rgb(theme.line_menu))
        .child(tabs_header);

    if props.active_tab == TracksMenuTab::Tracks {
        let mut sub_section = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(theme.accent))
                    .child("SUBTÍTULO"),
            )
            .child({
                let on_action = on_action.clone();
                div()
                    .id("menu-add-sub")
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .text_xs()
                    .bg(rgb(theme.bg_add_sub))
                    .hover(|s| s.bg(rgb(theme.bg_add_sub_hover)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            cx.stop_propagation();
                            on_action(this, TracksMenuAction::AddSubtitleFile, win, cx);
                        }),
                    )
                    .child("+ Añadir archivo de subtítulos...")
            })
            .child({
                let on_action = on_action.clone();
                div()
                    .id("menu-sub-off")
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .text_xs()
                    .bg(if !any_sub_selected {
                        rgb(theme.bg_selected)
                    } else {
                        rgb(theme.bg_option)
                    })
                    .hover(|s| s.bg(rgb(theme.bg_option_hover)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            cx.stop_propagation();
                            on_action(
                                this,
                                TracksMenuAction::SelectSubtitleTrack(
                                    None,
                                    "Deshabilitado".to_string(),
                                ),
                                win,
                                cx,
                            );
                        }),
                    )
                    .child(if !any_sub_selected {
                        "• Deshabilitar"
                    } else {
                        "  Deshabilitar"
                    })
            });

        if sub_tracks.is_empty() {
            sub_section = sub_section.child(
                div()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .text_color(rgb(theme.text_secondary))
                    .child("Sin subtítulos integrados"),
            );
        } else {
            for (idx, track) in sub_tracks {
                let label = track.display_label(idx + 1);
                let track_id = track.id;
                let selected = track.selected;
                let display = if selected {
                    format!("• {}", label)
                } else {
                    format!("  {}", label)
                };
                let on_action = on_action.clone();
                sub_section = sub_section.child(
                    div()
                        .id(("menu-sub-track", track_id as u64))
                        .w_full()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .text_xs()
                        .bg(if selected {
                            rgb(theme.bg_selected)
                        } else {
                            rgb(theme.bg_option)
                        })
                        .hover(|s| s.bg(rgb(theme.bg_option_hover)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_action(
                                    this,
                                    TracksMenuAction::SelectSubtitleTrack(
                                        Some(track_id),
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

        let mut audio_section = div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_2()
            .border_t_1()
            .border_color(rgb(theme.line_separator))
            .child(div().text_xs().text_color(rgb(theme.accent)).child("AUDIO"))
            .child({
                let on_action = on_action.clone();
                div()
                    .id("menu-audio-off")
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .text_xs()
                    .bg(if !any_audio_selected {
                        rgb(theme.bg_selected)
                    } else {
                        rgb(theme.bg_option)
                    })
                    .hover(|s| s.bg(rgb(theme.bg_option_hover)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            cx.stop_propagation();
                            on_action(
                                this,
                                TracksMenuAction::SelectAudioTrack(
                                    None,
                                    "Deshabilitado".to_string(),
                                ),
                                win,
                                cx,
                            );
                        }),
                    )
                    .child(if !any_audio_selected {
                        "• Deshabilitar"
                    } else {
                        "  Deshabilitar"
                    })
            });

        if audio_tracks.is_empty() {
            audio_section = audio_section.child(
                div()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .text_color(rgb(theme.text_secondary))
                    .child("Sin pistas de audio integradas"),
            );
        } else {
            for (idx, track) in audio_tracks {
                let label = track.display_label(idx + 1);
                let track_id = track.id;
                let selected = track.selected;
                let display = if selected {
                    format!("• {}", label)
                } else {
                    format!("  {}", label)
                };
                let on_action = on_action.clone();
                audio_section = audio_section.child(
                    div()
                        .id(("menu-audio-track", track_id as u64))
                        .w_full()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .text_xs()
                        .bg(if selected {
                            rgb(theme.bg_selected)
                        } else {
                            rgb(theme.bg_option)
                        })
                        .hover(|s| s.bg(rgb(theme.bg_option_hover)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_action(
                                    this,
                                    TracksMenuAction::SelectAudioTrack(
                                        Some(track_id),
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

        let sync_section = div()
            .flex()
            .flex_col()
            .gap_2()
            .pt_2()
            .border_t_1()
            .border_color(rgb(theme.line_separator))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .child(format!("Retraso subtítulo: {:+.1}s", props.sub_delay))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap_1()
                                    .child({
                                        let on_action = on_action.clone();
                                        div()
                                            .id("btn-sub-delay-minus")
                                            .px_2()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(rgb(theme.bg_button))
                                            .hover(|s| s.bg(rgb(theme.bg_hover)))
                                            .cursor_pointer()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, win, cx| {
                                                    cx.stop_propagation();
                                                    on_action(
                                                        this,
                                                        TracksMenuAction::AdjustSubDelay(-0.5),
                                                        win,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child("−0.5s")
                                    })
                                    .child({
                                        let on_action = on_action.clone();
                                        div()
                                            .id("btn-sub-delay-plus")
                                            .px_2()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(rgb(theme.bg_button))
                                            .hover(|s| s.bg(rgb(theme.bg_hover)))
                                            .cursor_pointer()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, win, cx| {
                                                    cx.stop_propagation();
                                                    on_action(
                                                        this,
                                                        TracksMenuAction::AdjustSubDelay(0.5),
                                                        win,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child("+0.5s")
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme.text_secondary))
                            .child("Adelanta (−) o atrasa (+) los subtítulos respecto a la voz."),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .child(format!("Retraso audio: {:+.1}s", props.audio_delay))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap_1()
                                    .child({
                                        let on_action = on_action.clone();
                                        div()
                                            .id("btn-audio-delay-minus")
                                            .px_2()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(rgb(theme.bg_button))
                                            .hover(|s| s.bg(rgb(theme.bg_hover)))
                                            .cursor_pointer()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, win, cx| {
                                                    cx.stop_propagation();
                                                    on_action(
                                                        this,
                                                        TracksMenuAction::AdjustAudioDelay(-0.1),
                                                        win,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child("−0.1s")
                                    })
                                    .child({
                                        let on_action = on_action.clone();
                                        div()
                                            .id("btn-audio-delay-plus")
                                            .px_2()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(rgb(theme.bg_button))
                                            .hover(|s| s.bg(rgb(theme.bg_hover)))
                                            .cursor_pointer()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, win, cx| {
                                                    cx.stop_propagation();
                                                    on_action(
                                                        this,
                                                        TracksMenuAction::AdjustAudioDelay(0.1),
                                                        win,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child("+0.1s")
                                    }),
                            ),
                    )
                    .child(
                        div().text_xs().text_color(rgb(theme.text_secondary)).child(
                            "Adelanta (−) o atrasa (+) el audio si está desfasado del video.",
                        ),
                    ),
            );

        popup_menu = popup_menu
            .child(sub_section)
            .child(audio_section)
            .child(sync_section);
    } else {
        let st = props.sub_style;
        let fonts = font_manager::SUBTITLE_FONTS;

        let mut font_row = div().flex().flex_row().flex_wrap().gap_1();
        for (f_idx, font_name) in fonts.iter().enumerate() {
            let active = st.font_family == *font_name;
            let fname = font_name.to_string();
            let on_action = on_action.clone();
            font_row = font_row.child(
                div()
                    .id(("sub-font", f_idx as u64))
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .cursor_pointer()
                    .text_xs()
                    .bg(if active {
                        rgb(theme.bg_selected)
                    } else {
                        rgb(theme.bg_option)
                    })
                    .text_color(if active {
                        rgb(theme.accent)
                    } else {
                        rgb(theme.text)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            cx.stop_propagation();
                            on_action(
                                this,
                                TracksMenuAction::SetFontFamily(fname.clone()),
                                win,
                                cx,
                            );
                        }),
                    )
                    .child(*font_name),
            );
        }

        let mut color_row = div().flex().flex_row().flex_wrap().gap_1();
        for (c_idx, preset) in subtitle_presets::COLOR_PRESETS.iter().enumerate() {
            let active = props.sub_color_hex.eq_ignore_ascii_case(preset.hex_rgb);
            let hex_val = preset.hex_rgb.to_string();
            let on_action = on_action.clone();
            color_row = color_row.child(
                div()
                    .id(("sub-color", c_idx as u64))
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .cursor_pointer()
                    .text_xs()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .bg(if active {
                        rgb(theme.bg_selected)
                    } else {
                        rgb(theme.bg_option)
                    })
                    .text_color(if active {
                        rgb(theme.accent)
                    } else {
                        rgb(theme.text)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            cx.stop_propagation();
                            on_action(
                                this,
                                TracksMenuAction::SetColorHex(hex_val.clone()),
                                win,
                                cx,
                            );
                        }),
                    )
                    .child(
                        div()
                            .w(px(10.0))
                            .h(px(10.0))
                            .rounded_full()
                            .bg(rgb(preset.preview_rgb))
                            .border_1()
                            .border_color(rgb(0x000000)),
                    )
                    .child(preset.label),
            );
        }

        {
            let on_action = on_action.clone();
            color_row = color_row.child(
                div()
                    .id("btn-sub-contrast-preset")
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .cursor_pointer()
                    .text_xs()
                    .bg(rgb(theme.bg_button))
                    .hover(|s| s.bg(rgb(theme.bg_hover)))
                    .text_color(rgb(theme.accent))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            cx.stop_propagation();
                            on_action(this, TracksMenuAction::ApplyOptimalContrast, win, cx);
                        }),
                    )
                    .child("Contraste óptimo"),
            );
        }

        let style_panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .child(format!("Tamaño: {:.0} px", st.font_size))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child({
                                let on_action = on_action.clone();
                                div()
                                    .id("btn-sub-size-minus")
                                    .px_2()
                                    .py_1()
                                    .rounded_sm()
                                    .bg(rgb(theme.bg_button))
                                    .hover(|s| s.bg(rgb(theme.bg_hover)))
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, win, cx| {
                                            cx.stop_propagation();
                                            on_action(
                                                this,
                                                TracksMenuAction::AdjustFontSize(-4.0),
                                                win,
                                                cx,
                                            );
                                        }),
                                    )
                                    .child("A−")
                            })
                            .child({
                                let on_action = on_action.clone();
                                div()
                                    .id("btn-sub-size-plus")
                                    .px_2()
                                    .py_1()
                                    .rounded_sm()
                                    .bg(rgb(theme.bg_button))
                                    .hover(|s| s.bg(rgb(theme.bg_hover)))
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, win, cx| {
                                            cx.stop_propagation();
                                            on_action(
                                                this,
                                                TracksMenuAction::AdjustFontSize(4.0),
                                                win,
                                                cx,
                                            );
                                        }),
                                    )
                                    .child("A+")
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme.text_secondary))
                            .child("Fuente"),
                    )
                    .child(font_row)
                    .when(props.font_installing, |el| {
                        let font_msg = if let Some(fname) = props.current_installing_font {
                            format!("Instalando fuentes ({fname})...")
                        } else {
                            "Instalando fuentes...".to_string()
                        };
                        el.child(
                            div()
                                .text_xs()
                                .text_color(rgb(theme.accent))
                                .child(font_msg),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme.text_secondary))
                            .child("Color y legibilidad (borde negro)"),
                    )
                    .child(color_row),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child({
                                let on_action = on_action.clone();
                                div()
                                    .id("btn-sub-bold")
                                    .px_2()
                                    .py_1()
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .bg(if st.bold {
                                        rgb(theme.bg_selected)
                                    } else {
                                        rgb(theme.bg_button)
                                    })
                                    .text_color(if st.bold {
                                        rgb(theme.accent)
                                    } else {
                                        rgb(theme.text)
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, win, cx| {
                                            cx.stop_propagation();
                                            on_action(this, TracksMenuAction::ToggleBold, win, cx);
                                        }),
                                    )
                                    .child("Negrita")
                            })
                            .child({
                                let on_action = on_action.clone();
                                div()
                                    .id("btn-sub-italic")
                                    .px_2()
                                    .py_1()
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .bg(if st.italic {
                                        rgb(theme.bg_selected)
                                    } else {
                                        rgb(theme.bg_button)
                                    })
                                    .text_color(if st.italic {
                                        rgb(theme.accent)
                                    } else {
                                        rgb(theme.text)
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, win, cx| {
                                            cx.stop_propagation();
                                            on_action(
                                                this,
                                                TracksMenuAction::ToggleItalic,
                                                win,
                                                cx,
                                            );
                                        }),
                                    )
                                    .child("Cursiva")
                            })
                            .child({
                                let on_action = on_action.clone();
                                div()
                                    .id("btn-sub-underline")
                                    .px_2()
                                    .py_1()
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .bg(if st.underline {
                                        rgb(theme.bg_selected)
                                    } else {
                                        rgb(theme.bg_button)
                                    })
                                    .text_color(if st.underline {
                                        rgb(theme.accent)
                                    } else {
                                        rgb(theme.text)
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, win, cx| {
                                            cx.stop_propagation();
                                            on_action(
                                                this,
                                                TracksMenuAction::ToggleUnderline,
                                                win,
                                                cx,
                                            );
                                        }),
                                    )
                                    .child("Subrayado")
                            }),
                    )
                    .child({
                        let on_action = on_action.clone();
                        div()
                            .id("btn-sub-text-opacity")
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .bg(rgb(theme.bg_button))
                            .hover(|s| s.bg(rgb(theme.bg_hover)))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    cx.stop_propagation();
                                    on_action(this, TracksMenuAction::CycleTextOpacity, win, cx);
                                }),
                            )
                            .child(format!("Texto {}%", st.text_opacity))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .child({
                        let on_action = on_action.clone();
                        div()
                            .id("btn-sub-border")
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .bg(rgb(theme.bg_button))
                            .hover(|s| s.bg(rgb(theme.bg_hover)))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    cx.stop_propagation();
                                    on_action(this, TracksMenuAction::CycleBorderSize, win, cx);
                                }),
                            )
                            .child(format!("Borde: {:.1}", st.border_size))
                    })
                    .child({
                        let on_action = on_action.clone();
                        div()
                            .id("btn-sub-shadow")
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .bg(rgb(theme.bg_button))
                            .hover(|s| s.bg(rgb(theme.bg_hover)))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    cx.stop_propagation();
                                    on_action(this, TracksMenuAction::CycleShadowOffset, win, cx);
                                }),
                            )
                            .child(format!("Sombra: {:.1}", st.shadow_offset))
                    })
                    .child({
                        let on_action = on_action.clone();
                        div()
                            .id("btn-sub-back")
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .bg(rgb(theme.bg_button))
                            .hover(|s| s.bg(rgb(theme.bg_hover)))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    cx.stop_propagation();
                                    on_action(this, TracksMenuAction::CycleBackOpacity, win, cx);
                                }),
                            )
                            .child(format!("Fondo: {}%", st.back_opacity))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .child(format!("Ancho máx: ~{} car./línea", st.max_chars_per_line))
                    .child({
                        let on_action = on_action.clone();
                        div()
                            .id("btn-sub-width")
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .bg(rgb(theme.bg_button))
                            .hover(|s| s.bg(rgb(theme.bg_hover)))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    cx.stop_propagation();
                                    on_action(this, TracksMenuAction::CycleWidth, win, cx);
                                }),
                            )
                            .child(match st.margin_x {
                                25 => "Ancho: Amplio",
                                120 => "Ancho: 1-2 lín.",
                                _ => "Ancho: Compacto",
                            })
                    }),
            )
            .child({
                let on_action = on_action.clone();
                div()
                    .id("btn-sub-style-reset")
                    .pt_1()
                    .flex()
                    .justify_end()
                    .text_xs()
                    .text_color(rgb(theme.text_secondary))
                    .cursor_pointer()
                    .hover(|s| s.text_color(rgb(theme.accent)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            cx.stop_propagation();
                            on_action(this, TracksMenuAction::ResetSubStyle, win, cx);
                        }),
                    )
                    .child("Restablecer estilo predeterminado")
            });

        popup_menu = popup_menu.child(style_panel);
    }

    popup_menu.into_any_element()
}
