use crate::palette::{Theme, with_alpha};
use crate::temp_video_cache::TempQualityOption;
use crate::ui::icons::{LucideIcon, lucide_icon};
use gpui::*;

#[derive(Clone, Debug, Default)]
pub struct TempDownloadDialogState {
    pub open: bool,
    pub url: String,
    pub title: String,
    pub probing: bool,
    pub options: Vec<TempQualityOption>,
    pub probe_error: Option<String>,
    pub selected_idx: usize,
    pub mbps_input: String,
    pub mbps_focused: bool,
}

impl TempDownloadDialogState {
    pub fn open_probing(&mut self, url: String, title: String) {
        self.open = true;
        self.url = url;
        self.title = title;
        self.probing = true;
        self.options.clear();
        self.probe_error = None;
        self.selected_idx = 0;
        self.mbps_focused = false;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.probing = false;
        self.mbps_focused = false;
    }

    pub fn sync_limit_input(&mut self, limit_mbps: f64) {
        if !self.mbps_focused {
            if limit_mbps <= 0.0 {
                self.mbps_input.clear();
            } else if (limit_mbps.fract()).abs() < 0.05 {
                self.mbps_input = format!("{:.0}", limit_mbps);
            } else {
                self.mbps_input = format!("{:.1}", limit_mbps);
            }
        }
    }

    pub fn handle_key_down(&mut self, event: &KeyDownEvent) -> Option<TempDownloadDialogAction> {
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            return Some(TempDownloadDialogAction::Close);
        }

        if !self.mbps_focused {
            if key == "enter" && !self.probing && !self.options.is_empty() {
                return Some(TempDownloadDialogAction::ConfirmDownload);
            }
            return None;
        }

        match key {
            "backspace" => {
                self.mbps_input.pop();
                let parsed = self.mbps_input.trim().parse::<f64>().unwrap_or(0.0);
                return Some(TempDownloadDialogAction::SetLimitMbps(parsed));
            }
            "enter" => {
                self.mbps_focused = false;
                let parsed = self.mbps_input.trim().parse::<f64>().unwrap_or(0.0);
                return Some(TempDownloadDialogAction::SetLimitMbps(parsed));
            }
            _ => {
                if let Some(ch) = event.keystroke.key_char.as_deref() {
                    for c in ch.chars() {
                        if c.is_ascii_digit() {
                            if self.mbps_input.len() < 5 {
                                self.mbps_input.push(c);
                            }
                        } else if (c == '.' || c == ',') && !self.mbps_input.contains('.') {
                            self.mbps_input.push('.');
                        }
                    }
                    let parsed = self.mbps_input.trim().parse::<f64>().unwrap_or(0.0);
                    return Some(TempDownloadDialogAction::SetLimitMbps(parsed));
                }
            }
        }

        None
    }
}

#[derive(Clone, Debug)]
pub enum TempDownloadDialogAction {
    Close,
    SelectOption(usize),
    SetLimitMbps(f64),
    ToggleHalfLimit,
    FocusMbpsInput(bool),
    ConfirmDownload,
}

fn format_mbps(mbps: f64) -> String {
    if mbps <= 0.0 {
        "Sin límite".to_string()
    } else if (mbps.fract()).abs() < 0.05 {
        format!("{:.0} Mbps", mbps)
    } else {
        format!("{:.1} Mbps", mbps)
    }
}

pub fn render_temp_download_dialog<V: 'static>(
    state: &TempDownloadDialogState,
    limit_mbps: f64,
    use_half: bool,
    active_downloads: usize,
    theme: &Theme,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, TempDownloadDialogAction, &mut Window, &mut Context<V>) + 'static + Clone,
) -> AnyElement {
    let t = theme;
    let effective_mbps = if limit_mbps > 0.0 && use_half {
        (limit_mbps * 0.5).max(0.5)
    } else {
        limit_mbps
    };

    let mbps_display = if state.mbps_focused {
        if state.mbps_input.is_empty() {
            "0".to_string()
        } else {
            state.mbps_input.clone()
        }
    } else if limit_mbps <= 0.0 {
        "0".to_string()
    } else if (limit_mbps.fract()).abs() < 0.05 {
        format!("{:.0}", limit_mbps)
    } else {
        format!("{:.1}", limit_mbps)
    };

    let on_close_bg = on_action.clone();
    let on_close_btn = on_action.clone();
    let on_cancel_btn = on_action.clone();
    let on_confirm_btn = on_action.clone();
    let on_half_btn = on_action.clone();
    let on_focus_input = on_action.clone();

    let mut quality_list = div()
        .id("temp-dl-quality-list")
        .w_full()
        .max_h(px(220.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1p5();

    if state.probing {
        quality_list = quality_list.child(
            div()
                .w_full()
                .p_3()
                .rounded_md()
                .bg(rgb(t.bg_option))
                .border_1()
                .border_color(rgb(t.line_separator))
                .text_xs()
                .text_color(rgb(t.text_secondary))
                .child("Consultando calidades y peso estimado..."),
        );
    } else if let Some(err) = state.probe_error.as_ref() {
        quality_list = quality_list.child(
            div()
                .w_full()
                .p_3()
                .rounded_md()
                .bg(rgba(with_alpha(t.error, 0x22)))
                .border_1()
                .border_color(rgb(t.error))
                .text_xs()
                .text_color(rgb(t.error))
                .child(err.clone()),
        );
    } else if state.options.is_empty() {
        quality_list = quality_list.child(
            div()
                .w_full()
                .p_3()
                .rounded_md()
                .bg(rgb(t.bg_option))
                .border_1()
                .border_color(rgb(t.line_separator))
                .text_xs()
                .text_color(rgb(t.text_secondary))
                .child("No hay calidades disponibles para este enlace."),
        );
    } else {
        for (idx, opt) in state.options.iter().enumerate() {
            let selected = idx == state.selected_idx;
            let on_sel = on_action.clone();
            quality_list = quality_list.child(
                div()
                    .id(("temp-dl-opt", idx))
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(if selected { t.bg_selected } else { t.bg_option }))
                    .hover(|s| {
                        s.bg(rgb(if selected {
                            t.bg_selected
                        } else {
                            t.bg_option_hover
                        }))
                    })
                    .border_1()
                    .border_color(rgb(if selected { t.accent } else { t.line_separator }))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            on_sel(this, TempDownloadDialogAction::SelectOption(idx), win, cx);
                        }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(rgb(t.text))
                            .child(opt.label.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(if selected { t.accent } else { t.text_secondary }))
                            .child(opt.size_label.clone()),
                    ),
            );
        }
    }

    let presets: [(f64, &str); 6] = [
        (0.0, "Sin límite"),
        (5.0, "5 Mbps"),
        (10.0, "10 Mbps"),
        (15.0, "15 Mbps"),
        (25.0, "25 Mbps"),
        (50.0, "50 Mbps"),
    ];

    let mut preset_row = div().w_full().flex().flex_row().flex_wrap().gap_1p5();
    for (idx, (val, label)) in presets.iter().enumerate() {
        let active = (limit_mbps - *val).abs() < 0.05;
        let on_preset = on_action.clone();
        let target_val = *val;
        preset_row = preset_row.child(
            div()
                .id(("temp-dl-preset", idx))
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
                        on_preset(
                            this,
                            TempDownloadDialogAction::SetLimitMbps(target_val),
                            win,
                            cx,
                        );
                    }),
                )
                .child(*label),
        );
    }

    let on_minus_1 = on_action.clone();
    let on_plus_1 = on_action.clone();
    let on_plus_5 = on_action;

    let custom_rate_row = div()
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
                        .text_xs()
                        .text_color(rgb(t.text_secondary))
                        .child("Tope personalizado (Mbps):"),
                )
                .child(
                    div()
                        .id("temp-dl-mbps-input")
                        .min_w(px(64.0))
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .cursor_text()
                        .bg(rgb(t.bg_root))
                        .border_1()
                        .border_color(rgb(if state.mbps_focused {
                            t.accent
                        } else {
                            t.line_separator
                        }))
                        .text_xs()
                        .text_color(rgb(t.text))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                on_focus_input(
                                    this,
                                    TempDownloadDialogAction::FocusMbpsInput(true),
                                    win,
                                    cx,
                                );
                            }),
                        )
                        .child(format!("{mbps_display} Mbps")),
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
                        .id("temp-dl-minus-1")
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(rgb(t.bg_add_sub))
                        .hover(|s| s.bg(rgb(t.bg_add_sub_hover)))
                        .text_xs()
                        .text_color(rgb(t.text))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                let next = (limit_mbps - 1.0).max(0.0);
                                on_minus_1(
                                    this,
                                    TempDownloadDialogAction::SetLimitMbps(next),
                                    win,
                                    cx,
                                );
                            }),
                        )
                        .child("-1"),
                )
                .child(
                    div()
                        .id("temp-dl-plus-1")
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(rgb(t.bg_add_sub))
                        .hover(|s| s.bg(rgb(t.bg_add_sub_hover)))
                        .text_xs()
                        .text_color(rgb(t.text))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                let next = (limit_mbps + 1.0).min(500.0);
                                on_plus_1(
                                    this,
                                    TempDownloadDialogAction::SetLimitMbps(next),
                                    win,
                                    cx,
                                );
                            }),
                        )
                        .child("+1"),
                )
                .child(
                    div()
                        .id("temp-dl-plus-5")
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(rgb(t.bg_add_sub))
                        .hover(|s| s.bg(rgb(t.bg_add_sub_hover)))
                        .text_xs()
                        .text_color(rgb(t.text))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                let next = (limit_mbps + 5.0).min(500.0);
                                on_plus_5(
                                    this,
                                    TempDownloadDialogAction::SetLimitMbps(next),
                                    win,
                                    cx,
                                );
                            }),
                        )
                        .child("+5"),
                ),
        );

    let half_toggle_row = div()
        .id("temp-dl-half-toggle")
        .w_full()
        .px_2p5()
        .py_2()
        .rounded_sm()
        .cursor_pointer()
        .bg(rgb(if use_half { t.bg_selected } else { t.bg_option }))
        .hover(|s| s.bg(rgb(t.bg_option_hover)))
        .border_1()
        .border_color(rgb(if use_half { t.accent } else { t.line_separator }))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev, win, cx| {
                on_half_btn(this, TempDownloadDialogAction::ToggleHalfLimit, win, cx);
            }),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(t.text))
                .child("Usar la mitad del tope para no saturar la red"),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(if use_half { t.accent } else { t.text_secondary }))
                .child(if use_half {
                    format!("Activo ({})", format_mbps(effective_mbps))
                } else {
                    format!("Inactivo ({})", format_mbps(effective_mbps))
                }),
        );

    let footer = div()
        .w_full()
        .pt_2()
        .border_t_1()
        .border_color(rgb(t.line_separator))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .text_xs()
                .text_color(rgb(t.text_secondary))
                .child(format!(
                    "Descargas activas: {active_downloads} · Se borra al cerrar"
                )),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .id("temp-dl-cancel")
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
                                on_cancel_btn(this, TempDownloadDialogAction::Close, win, cx);
                            }),
                        )
                        .child("Cancelar"),
                )
                .child(if !state.probing && !state.options.is_empty() {
                    div()
                        .id("temp-dl-start")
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
                                on_confirm_btn(
                                    this,
                                    TempDownloadDialogAction::ConfirmDownload,
                                    win,
                                    cx,
                                );
                            }),
                        )
                        .child("Descargar temporal")
                } else {
                    div()
                        .id("temp-dl-start-disabled")
                        .px_3()
                        .py_1p5()
                        .rounded_sm()
                        .bg(rgb(t.bg_button))
                        .border_1()
                        .border_color(rgb(t.line_separator))
                        .text_xs()
                        .text_color(rgb(t.text_secondary))
                        .child("Descargar temporal")
                }),
        );

    let card = div()
        .id("temp-dl-card")
        .w(px(540.0))
        .max_w(px(620.0))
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
            cx.listener(|_this, _ev, _win, cx| {
                cx.stop_propagation();
            }),
        )
        .child(
            div()
                .w_full()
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
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(t.text))
                                .child("Sin cortes (Descarga temporal)"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(t.text_secondary))
                                .truncate()
                                .child(state.title.clone()),
                        ),
                )
                .child(
                    div()
                        .id("temp-dl-close")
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
                                on_close_btn(this, TempDownloadDialogAction::Close, win, cx);
                            }),
                        )
                        .child(lucide_icon(LucideIcon::X, 14.0, t.text)),
                ),
        )
        .child(quality_list)
        .child(
            div()
                .w_full()
                .pt_2()
                .border_t_1()
                .border_color(rgb(t.line_separator))
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(t.text))
                        .child("Límite de velocidad de descarga"),
                )
                .child(preset_row)
                .child(custom_rate_row)
                .child(half_toggle_row),
        )
        .child(footer);

    div()
        .id("temp-dl-backdrop")
        .absolute()
        .inset_0()
        .bg(rgba(with_alpha(t.bg_root, 0xCC)))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev, win, cx| {
                on_close_bg(this, TempDownloadDialogAction::Close, win, cx);
            }),
        )
        .child(card)
        .into_any_element()
}
