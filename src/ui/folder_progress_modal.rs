use crate::palette::{Theme, with_alpha};
use crate::playback_store::FolderProgressItem;
use crate::ui::icons::{LucideIcon, lucide_icon};
use gpui::{AnyElement, Context, FontWeight, MouseButton, Window, div, prelude::*, px, rgb, rgba};

#[derive(Clone, Debug)]
pub struct FolderProgressPrompt {
    pub raw_paths: Vec<String>,
    pub collected_paths: Vec<String>,
    pub progress_items: Vec<FolderProgressItem>,
}

pub enum FolderProgressAction {
    RestartAll,
    ContinueProgress,
    Cancel,
}

fn format_mmss(secs: f64) -> String {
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

pub fn render_folder_progress_modal<V: 'static>(
    prompt: &FolderProgressPrompt,
    theme: &Theme,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, FolderProgressAction, &mut Window, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let watched_count = prompt.progress_items.iter().filter(|i| i.watched).count();
    let watching_count = prompt.progress_items.len().saturating_sub(watched_count);

    let summary = match (watching_count, watched_count) {
        (w, v) if w > 0 && v > 0 => {
            format!("{w} en progreso y {v} ya visto(s) dentro de esta carpeta.")
        }
        (w, 0) => format!("{w} archivo(s) en progreso dentro de esta carpeta."),
        (0, v) => format!("{v} archivo(s) ya visto(s) dentro de esta carpeta."),
        _ => "Se detectó progreso guardado.".to_string(),
    };

    let mut list_col = div()
        .flex()
        .flex_col()
        .gap_1()
        .max_h(px(220.0))
        .overflow_hidden();
    let max_visible = 7usize;
    for (idx, item) in prompt.progress_items.iter().take(max_visible).enumerate() {
        let badge_text = if item.watched {
            "Visto".to_string()
        } else {
            format!(
                "Viendo · {} / {}",
                format_mmss(item.position),
                format_mmss(item.duration)
            )
        };
        let badge_color = if item.watched { 0x4ADE80 } else { theme.accent };

        list_col = list_col.child(
            div()
                .id(("fp-item", idx as u64))
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .bg(rgb(theme.bg_option))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(rgb(theme.text))
                        .truncate()
                        .child(item.title.clone()),
                )
                .child(
                    div()
                        .px_1p5()
                        .py_0p5()
                        .rounded_sm()
                        .bg(rgb(theme.bg_button))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(badge_color))
                        .child(badge_text),
                ),
        );
    }

    if prompt.progress_items.len() > max_visible {
        let extra = prompt.progress_items.len() - max_visible;
        list_col = list_col.child(
            div()
                .px_2()
                .py_1()
                .text_xs()
                .text_color(rgb(theme.text_secondary))
                .child(format!("… y {extra} archivo(s) más con progreso guardado")),
        );
    }

    let on_cancel_bg = on_action.clone();
    let on_cancel_x = on_action.clone();
    let on_restart = on_action.clone();
    let on_continue = on_action;

    div()
        .id("folder-progress-backdrop")
        .occlude()
        .absolute()
        .inset_0()
        .bg(rgba(with_alpha(theme.bg_root, 0xB8)))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev, win, cx| {
                cx.stop_propagation();
                on_cancel_bg(this, FolderProgressAction::Cancel, win, cx);
            }),
        )
        .child(
            div()
                .id("folder-progress-card")
                .w(px(470.0))
                .p_4()
                .rounded_md()
                .bg(rgb(theme.bg_panel))
                .border_1()
                .border_color(rgb(theme.line_menu))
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
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme.accent))
                                .child("PROGRESO PREVIO EN LA CARPETA"),
                        )
                        .child(
                            div()
                                .id("fp-close")
                                .w(px(22.0))
                                .h(px(22.0))
                                .rounded_sm()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        cx.stop_propagation();
                                        on_cancel_x(this, FolderProgressAction::Cancel, win, cx);
                                    }),
                                )
                                .child(lucide_icon(LucideIcon::X, 12.0, theme.text_secondary)),
                        ),
                )
                .child(div().text_sm().text_color(rgb(theme.text)).child(summary))
                .child(list_col)
                .child(
                    div()
                        .pt_1()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .child(
                            div()
                                .id("fp-restart")
                                .px_3()
                                .py_1p5()
                                .rounded_sm()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .cursor_pointer()
                                .text_xs()
                                .text_color(rgb(theme.text))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        cx.stop_propagation();
                                        on_restart(this, FolderProgressAction::RestartAll, win, cx);
                                    }),
                                )
                                .child("Reiniciar progreso"),
                        )
                        .child(
                            div()
                                .id("fp-continue")
                                .px_3()
                                .py_1p5()
                                .rounded_sm()
                                .bg(rgb(theme.bg_play))
                                .hover(|s| s.bg(rgb(theme.bg_play_hover)))
                                .border_1()
                                .border_color(rgb(theme.accent))
                                .cursor_pointer()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme.text))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        cx.stop_propagation();
                                        on_continue(
                                            this,
                                            FolderProgressAction::ContinueProgress,
                                            win,
                                            cx,
                                        );
                                    }),
                                )
                                .child("Continuar donde quedé"),
                        ),
                ),
        )
        .into_any_element()
}
