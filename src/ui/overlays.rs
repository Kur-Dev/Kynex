use crate::palette::{Theme, with_alpha};
use crate::ui::icons::{LucideIcon, lucide_icon};
use gpui::*;

#[derive(Clone, Debug)]
pub enum TempCancelAction {
    ConfirmCancel(String),
    KeepDownloading,
}

pub fn render_top_alert_banner(msg: &str, theme: &Theme) -> AnyElement {
    div()
        .absolute()
        .top(px(16.0))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            div()
                .max_w(px(620.0))
                .px_4()
                .py_2()
                .rounded_md()
                .bg(rgba(with_alpha(theme.bg_panel, 0xF2)))
                .border_1()
                .border_color(rgb(theme.accent))
                .shadow_lg()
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
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme.text))
                        .child(msg.to_string()),
                ),
        )
        .into_any_element()
}

pub fn render_temp_cancel_confirm_modal<V: 'static>(
    url: &str,
    title: &str,
    theme: &Theme,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, TempCancelAction, &mut Window, &mut Context<V>) + 'static + Clone,
) -> AnyElement {
    let url_confirm = url.to_string();
    let on_bg = on_action.clone();
    let on_close = on_action.clone();
    let on_keep = on_action.clone();
    let on_confirm = on_action;

    div()
        .id("temp-cancel-backdrop")
        .absolute()
        .inset_0()
        .bg(rgba(with_alpha(theme.bg_root, 0xCC)))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev, win, cx| {
                on_bg(this, TempCancelAction::KeepDownloading, win, cx);
            }),
        )
        .child(
            div()
                .id("temp-cancel-card")
                .w(px(440.0))
                .p_4()
                .rounded_lg()
                .bg(rgb(theme.bg_panel))
                .border_1()
                .border_color(rgb(theme.line_menu))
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
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme.text))
                                .child("¿Cancelar descarga temporal?"),
                        )
                        .child(
                            div()
                                .id("temp-cancel-x")
                                .w(px(24.0))
                                .h(px(24.0))
                                .rounded_sm()
                                .cursor_pointer()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .flex()
                                .items_center()
                                .justify_center()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        on_close(this, TempCancelAction::KeepDownloading, win, cx);
                                    }),
                                )
                                .child(lucide_icon(LucideIcon::X, 14.0, theme.text)),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.text_secondary))
                        .child(format!(
                            "Se detendrá la descarga de \"{title}\" y se eliminará el archivo temporal (.part) descargado hasta ahora."
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap_2()
                        .child(
                            div()
                                .id("temp-cancel-keep")
                                .px_3()
                                .py_1p5()
                                .rounded_sm()
                                .cursor_pointer()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .border_1()
                                .border_color(rgb(theme.line_separator))
                                .text_xs()
                                .text_color(rgb(theme.text))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        on_keep(this, TempCancelAction::KeepDownloading, win, cx);
                                    }),
                                )
                                .child("Seguir descargando"),
                        )
                        .child(
                            div()
                                .id("temp-cancel-confirm")
                                .px_3()
                                .py_1p5()
                                .rounded_sm()
                                .cursor_pointer()
                                .bg(rgba(with_alpha(theme.error, 0x33)))
                                .hover(|s| s.bg(rgba(with_alpha(theme.error, 0x55))))
                                .border_1()
                                .border_color(rgb(theme.error))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme.error))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        on_confirm(
                                            this,
                                            TempCancelAction::ConfirmCancel(url_confirm.clone()),
                                            win,
                                            cx,
                                        );
                                    }),
                                )
                                .child("Sí, cancelar y borrar"),
                        ),
                ),
        )
        .into_any_element()
}
