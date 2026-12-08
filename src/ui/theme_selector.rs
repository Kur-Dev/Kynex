// ============================================================
// ui/theme_selector.rs
//
// Selector de temas flotante compacto, anclado a la derecha.
// Permite previsualizar en hover, aplicar al hacer clic o con
// teclado (↑ / ↓ / Enter / Esc), importar temas JSON, editar
// y eliminar temas personalizados, y abrir el editor en vivo.
// ============================================================

use crate::KynexApp;
use crate::palette::{Theme, is_builtin_theme_id};
use crate::ui::icons::{LucideIcon, lucide_icon};
use gpui::{Context, FontWeight, MouseButton, div, prelude::*, px, rgb};

/// Construye una pequeña muestra cuadrada de color de 12x12 px.
fn color_swatch(color: u32, border_color: u32) -> impl IntoElement {
    div()
        .w(px(12.0))
        .h(px(12.0))
        .rounded(px(2.0))
        .bg(rgb(color))
        .border_1()
        .border_color(rgb(border_color))
}

/// Renderiza el selector compacto de temas anclado a la derecha sobre la barra.
pub fn render_theme_selector(
    themes: &[Theme],
    active_saved_id: &str,
    focused_idx: usize,
    import_error: Option<&str>,
    startup_warnings: &[String],
    theme: &Theme,
    cx: &mut Context<KynexApp>,
) -> impl IntoElement {
    let mut rows = div().flex().flex_col().gap_1();

    for (idx, item) in themes.iter().enumerate() {
        let item_id = item.id.to_string();
        let is_active = item.id == active_saved_id;
        let is_focused = idx == focused_idx;
        let is_custom = !is_builtin_theme_id(&item.id);

        let row_bg = if is_active {
            theme.bg_selected
        } else {
            theme.bg_option
        };

        let edit_id = item_id.clone();
        let delete_id = item_id.clone();

        let row = div()
            .id(("theme-row", idx as u64))
            .px_2p5()
            .py_1p5()
            .rounded_md()
            .cursor_pointer()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_2()
            .bg(rgb(row_bg))
            .hover(|s| s.bg(rgb(theme.bg_option_hover)))
            .when(is_focused, |d| d.border_2().border_color(rgb(theme.accent)))
            .when(!is_focused, |d| d.border_2().border_color(rgb(row_bg)))
            .on_hover({
                let hover_id = item_id.clone();
                cx.listener(move |this, hovered: &bool, _win, cx| {
                    this.wake_controls();
                    if *hovered {
                        this.theme_focus_idx = idx;
                        this.preview_theme(&hover_id);
                    } else {
                        this.clear_preview_if(&hover_id);
                    }
                    cx.notify();
                })
            })
            .on_mouse_down(MouseButton::Left, {
                let click_id = item_id.clone();
                cx.listener(move |this, _ev, _win, cx| {
                    this.suppress_outside_close = true;
                    this.apply_theme(&click_id);
                    cx.notify();
                })
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(14.0))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme.accent))
                            .child(if is_active { "✓" } else { "" }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme.text))
                            .truncate()
                            .child(item.name.to_string()),
                    )
                    .when(item.id == "negro_violeta", |d| {
                        d.child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(rgb(theme.bg_button))
                                .text_xs()
                                .text_color(rgb(theme.text_time))
                                .child("Predeterminado"),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(color_swatch(item.bg_panel, theme.line_menu))
                    .child(color_swatch(item.bg_selected, theme.line_menu))
                    .child(color_swatch(item.text_secondary, theme.line_menu))
                    .child(color_swatch(item.accent, theme.line_menu))
                    .when(is_custom, |d| {
                        d.child(
                            div()
                                .id(("theme-edit", idx as u64))
                                .ml_1()
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .cursor_pointer()
                                .text_xs()
                                .text_color(rgb(theme.accent))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.suppress_outside_close = true;
                                        this.edit_custom_theme(&edit_id);
                                        cx.notify();
                                    }),
                                )
                                .child("✎"),
                        )
                        .child(
                            div()
                                .id(("theme-delete", idx as u64))
                                .w(px(20.0))
                                .h(px(20.0))
                                .rounded_sm()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.suppress_outside_close = true;
                                        this.delete_custom_theme_and_reload(&delete_id);
                                        cx.notify();
                                    }),
                                )
                                .child(lucide_icon(LucideIcon::Trash2, 11.0, theme.error)),
                        )
                    }),
            );

        rows = rows.child(row);
    }

    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .pb_2()
        .border_b_1()
        .border_color(rgb(theme.line_separator))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme.accent))
                .child("TEMA"),
        )
        .child(
            div()
                .id("btn-close-themes")
                .w(px(22.0))
                .h(px(22.0))
                .rounded_sm()
                .bg(rgb(theme.bg_button))
                .hover(|s| s.bg(rgb(theme.bg_hover)))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(rgb(theme.text_secondary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.suppress_outside_close = true;
                        this.close_theme_selector();
                        cx.notify();
                    }),
                )
                .child("✕"),
        );

    let mut footer = div()
        .pt_2()
        .border_t_1()
        .border_color(rgb(theme.line_separator))
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .id("btn-customize-theme")
                        .flex_1()
                        .px_2p5()
                        .py_1p5()
                        .rounded_md()
                        .bg(rgb(theme.bg_play))
                        .hover(|s| s.bg(rgb(theme.bg_play_hover)))
                        .cursor_pointer()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme.accent))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.suppress_outside_close = true;
                                this.open_theme_editor();
                                cx.notify();
                            }),
                        )
                        .child("Personalizar…"),
                )
                .child(
                    div()
                        .id("btn-add-theme")
                        .flex_1()
                        .px_2p5()
                        .py_1p5()
                        .rounded_md()
                        .bg(rgb(theme.bg_add_sub))
                        .hover(|s| s.bg(rgb(theme.bg_add_sub_hover)))
                        .cursor_pointer()
                        .text_xs()
                        .text_color(rgb(theme.text))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.suppress_outside_close = true;
                                this.pick_theme_dialog(cx);
                            }),
                        )
                        .child("+ Importar JSON"),
                ),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(theme.text_secondary))
                .child("Editá colores en vivo o importá una paleta JSON"),
        );

    if let Some(err) = import_error {
        footer = footer.child(
            div()
                .px_2()
                .py_1()
                .rounded_sm()
                .bg(rgb(theme.bg_option))
                .text_xs()
                .text_color(rgb(theme.error))
                .child(err.to_string()),
        );
    }

    for warn in startup_warnings {
        footer = footer.child(
            div()
                .px_2()
                .py_1()
                .rounded_sm()
                .bg(rgb(theme.bg_option))
                .text_xs()
                .text_color(rgb(theme.error))
                .child(format!("Ignorado al arrancar — {warn}")),
        );
    }

    div()
        .id("theme-selector-panel")
        .absolute()
        .bottom(px(82.0))
        .right_4()
        .w(px(360.0))
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .bg(rgb(theme.bg_panel))
        .rounded_md()
        .border_1()
        .border_color(rgb(theme.line_menu))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, _cx| {
                this.suppress_outside_close = true;
            }),
        )
        .child(header)
        .child(rows)
        .child(footer)
}
