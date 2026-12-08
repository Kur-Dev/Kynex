use crate::palette::Theme;
use crate::stream_quality::{StreamQuality, StreamQualityState};
use gpui::{AnyElement, Context, FontWeight, MouseButton, Window, div, prelude::*, px, rgb};

#[derive(Clone, Copy, Debug)]
pub enum QualityMenuAction {
    Select(StreamQuality),
    Close,
}

pub struct QualityMenuProps<'a> {
    pub state: &'a StreamQualityState,
    pub theme: &'a Theme,
}

pub fn render_quality_menu<V: 'static>(
    props: QualityMenuProps<'_>,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, QualityMenuAction, &mut Window, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let t = props.theme;

    let mut panel = div()
        .id("quality-menu-panel")
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_this, _ev, _win, cx| {
                cx.stop_propagation();
            }),
        )
        .absolute()
        .bottom(px(84.0))
        .right(px(160.0))
        .w(px(236.0))
        .p_2()
        .flex()
        .flex_col()
        .gap_1()
        .bg(rgb(t.bg_panel))
        .border_1()
        .border_color(rgb(t.line_menu))
        .rounded_md()
        .shadow_lg()
        .child(
            div()
                .px_2()
                .py_1()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(t.text))
                        .child("Calidad de video"),
                )
                .child({
                    let on_close = on_action.clone();
                    div()
                        .id("quality-menu-close")
                        .px_1p5()
                        .py_0p5()
                        .rounded_sm()
                        .cursor_pointer()
                        .text_xs()
                        .text_color(rgb(t.text_secondary))
                        .hover(|s| s.bg(rgb(t.bg_hover)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_close(this, QualityMenuAction::Close, win, cx);
                            }),
                        )
                        .child("✕")
                }),
        )
        .child(div().h(px(1.0)).bg(rgb(t.line_separator)));

    for (idx, q) in StreamQuality::ALL.iter().copied().enumerate() {
        let is_selected = props.state.mode == q;
        let on_sel = on_action.clone();
        let subtitle = if q == StreamQuality::Auto {
            format!("Actual: {}", props.state.active_auto_tier.label())
        } else {
            q.description().to_string()
        };

        panel = panel.child(
            div()
                .id(("quality-opt", idx as u64))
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
                .hover(|s| s.bg(rgb(t.bg_option_hover)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        cx.stop_propagation();
                        on_sel(this, QualityMenuAction::Select(q), win, cx);
                    }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(if is_selected {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(rgb(t.text))
                                .child(q.label()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(t.text_secondary))
                                .child(subtitle),
                        ),
                )
                .when(is_selected, |el| {
                    el.child(div().text_xs().text_color(rgb(t.accent)).child("✓"))
                }),
        );
    }

    panel.into_any_element()
}
