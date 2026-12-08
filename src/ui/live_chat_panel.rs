use crate::live_chat::{
    ChatMessageKind, ChatSegment, ChatStatus, LiveChatManager, LiveChatSnapshot,
};
use crate::palette::{Theme, with_alpha};
use crate::ui::controls_bar::CONTROLS_HEIGHT;
use gpui::{
    AnyElement, Context, FontWeight, KeyDownEvent, MouseButton, ObjectFit, Window, div, img,
    prelude::*, px, rgb, rgba,
};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug)]
pub enum LiveChatPanelAction {
    Close,
    Reconnect,
    FocusInput,
    SendMessage,
    SetEmoteSize(u32),
}

pub struct LiveChatPanelProps<'a> {
    pub snapshot: &'a LiveChatSnapshot,
    pub input_text: &'a str,
    pub input_focused: bool,
    pub emote_size: u32,
    pub show_bar: bool,
    pub theme: &'a Theme,
}

#[cfg(windows)]
fn is_caps_lock_on() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetKeyState(nVirtKey: i32) -> i16;
    }
    const VK_CAPITAL: i32 = 0x14;
    unsafe { (GetKeyState(VK_CAPITAL) & 1) != 0 }
}

#[cfg(not(windows))]
fn is_caps_lock_on() -> bool {
    false
}

fn is_emoji_char(c: char) -> bool {
    let cp = c as u32;
    matches!(
        cp,
        0x1F300..=0x1FAFF
            | 0x2600..=0x27BF
            | 0x2300..=0x23FF
            | 0x1F1E6..=0x1F1FF
            | 0xFE0E..=0xFE0F
            | 0x200D
            | 0x20E3
    )
}

fn split_text_and_emoji_runs(text: &str) -> Vec<(&str, bool)> {
    let mut runs = Vec::new();
    let mut start = 0usize;
    let mut cur_emoji: Option<bool> = None;

    for (idx, ch) in text.char_indices() {
        let is_em = is_emoji_char(ch);
        match cur_emoji {
            None => {
                cur_emoji = Some(is_em);
                start = idx;
            }
            Some(prev) if prev != is_em => {
                if idx > start {
                    runs.push((&text[start..idx], prev));
                }
                start = idx;
                cur_emoji = Some(is_em);
            }
            _ => {}
        }
    }

    if let Some(prev) = cur_emoji {
        if start < text.len() {
            runs.push((&text[start..], prev));
        }
    }
    runs
}

fn render_chat_message_body(
    segments: &[ChatSegment],
    emotes: &HashMap<String, PathBuf>,
    emote_size: u32,
    text_color: u32,
    fallback_color: u32,
) -> AnyElement {
    let em_px = emote_size.clamp(16, 96) as f32;
    let mut row = div()
        .w_full()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_x_1p5()
        .gap_y_1()
        .text_xs()
        .text_color(rgb(text_color));

    for seg in segments {
        match seg {
            ChatSegment::Emote { key, name } => {
                if let Some(path) = emotes.get(key) {
                    row = row.child(
                        img(path.clone())
                            .w(px(em_px))
                            .h(px(em_px))
                            .flex_shrink_0()
                            .object_fit(ObjectFit::Contain),
                    );
                } else {
                    row = row.child(
                        div()
                            .text_xs()
                            .text_color(rgb(fallback_color))
                            .child(format!(":{name}:")),
                    );
                }
            }
            ChatSegment::Text(chunk) => {
                for word in chunk.split_whitespace() {
                    let runs = split_text_and_emoji_runs(word);
                    if runs.len() == 1 && !runs[0].1 {
                        row = row.child(div().text_xs().child(word.to_string()));
                    } else {
                        let mut word_box = div().flex().flex_row().items_center();
                        for (run, is_em) in runs {
                            if is_em {
                                word_box = word_box.child(
                                    div()
                                        .font_family("Segoe UI Emoji")
                                        .text_xs()
                                        .child(run.to_string()),
                                );
                            } else {
                                word_box = word_box.child(div().text_xs().child(run.to_string()));
                            }
                        }
                        row = row.child(word_box);
                    }
                }
            }
        }
    }

    row.into_any_element()
}

pub fn handle_chat_input_key_down<V>(
    input: &mut String,
    focused: &mut bool,
    live_chat: &mut LiveChatManager,
    ev: &KeyDownEvent,
    cx: &mut Context<V>,
) {
    let key = ev.keystroke.key.as_str();
    let mods = &ev.keystroke.modifiers;
    let ctrl = mods.control || mods.platform;
    let alt = mods.alt;
    let shift = mods.shift;
    let uppercase = shift ^ is_caps_lock_on();

    match key {
        "escape" => {
            *focused = false;
        }
        "enter" => {
            let text = input.trim().to_string();
            if !text.is_empty() && live_chat.send_message(&text) {
                input.clear();
            }
        }
        "backspace" => {
            if ctrl {
                input.clear();
            } else {
                input.pop();
            }
        }
        "space" => {
            if !ctrl && !alt {
                input.push(' ');
            }
        }
        _ => {
            if ctrl && !alt && key.eq_ignore_ascii_case("v") {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let cleaned = text.replace(['\r', '\n', '\t'], " ");
                    input.push_str(&cleaned);
                }
            } else if !ctrl || alt {
                if let Some(ch) = ev.keystroke.key_char.as_deref() {
                    if !ch.is_empty() && !ch.chars().all(char::is_control) {
                        if !ctrl && !alt && ch.chars().all(|c| c.is_alphabetic()) {
                            if uppercase {
                                input.push_str(&ch.to_uppercase());
                            } else {
                                input.push_str(&ch.to_lowercase());
                            }
                        } else {
                            input.push_str(ch);
                        }
                        return;
                    }
                }
                if !ctrl && !alt && key.chars().count() == 1 {
                    if key.chars().all(|c| c.is_alphabetic()) {
                        if uppercase {
                            input.push_str(&key.to_uppercase());
                        } else {
                            input.push_str(&key.to_lowercase());
                        }
                    } else {
                        input.push_str(key);
                    }
                }
            }
        }
    }
}

pub fn render_live_chat_panel<V: 'static>(
    props: LiveChatPanelProps<'_>,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, LiveChatPanelAction, &mut Window, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let t = props.theme;
    let bottom_offset = if props.show_bar {
        CONTROLS_HEIGHT + 12.0
    } else {
        16.0
    };

    let platform_label = props
        .snapshot
        .platform
        .map(|p| p.label())
        .unwrap_or("Chat en vivo");

    let status_text = match &props.snapshot.status {
        ChatStatus::Connecting => "Conectando al chat…".to_string(),
        ChatStatus::Connected => "Conectado en directo".to_string(),
        ChatStatus::Error(err) => err.clone(),
    };

    let mut messages_box = div()
        .flex_1()
        .w_full()
        .px_3()
        .py_2()
        .flex()
        .flex_col()
        .justify_end()
        .gap_2()
        .overflow_hidden();

    if props.snapshot.messages.is_empty() {
        messages_box = messages_box.child(
            div()
                .text_xs()
                .text_color(rgb(t.text_secondary))
                .child(status_text.clone()),
        );
    } else {
        let visible_msgs = props
            .snapshot
            .messages
            .iter()
            .rev()
            .take(28)
            .collect::<Vec<_>>();
        for msg in visible_msgs.into_iter().rev() {
            match &msg.kind {
                ChatMessageKind::Event(badge) => {
                    messages_box = messages_box.child(
                        div()
                            .w_full()
                            .px_2()
                            .py_1p5()
                            .rounded_sm()
                            .bg(rgba(with_alpha(t.accent, 0x24)))
                            .border_1()
                            .border_color(rgba(with_alpha(t.accent, 0x66)))
                            .flex()
                            .flex_col()
                            .gap_0p5()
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
                                            .text_color(rgb(t.accent))
                                            .child(msg.author.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(t.accent))
                                            .child(badge.clone()),
                                    ),
                            )
                            .child(render_chat_message_body(
                                &msg.segments,
                                &props.snapshot.emotes,
                                props.emote_size,
                                t.text,
                                t.text_secondary,
                            )),
                    );
                }
                ChatMessageKind::Normal => {
                    let author_color = if msg.is_mod { t.accent } else { t.text_time };
                    messages_box = messages_box.child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(author_color))
                                    .child(msg.author.clone()),
                            )
                            .child(render_chat_message_body(
                                &msg.segments,
                                &props.snapshot.emotes,
                                props.emote_size,
                                t.text,
                                t.text_secondary,
                            )),
                    );
                }
            }
        }
    }

    let on_close = on_action.clone();
    let on_reconnect = on_action.clone();
    let on_focus = on_action.clone();
    let on_send = on_action.clone();
    let on_smaller = on_action.clone();
    let on_bigger = on_action;

    let current_em = props.emote_size.clamp(16, 96);
    let smaller_em = (current_em.saturating_sub(8)).max(16);
    let bigger_em = (current_em + 8).min(96);

    let can_send = props.snapshot.can_send;
    let display_input = if props.input_text.is_empty() {
        props.snapshot.send_hint.clone()
    } else if props.input_focused {
        format!("{}|", props.input_text)
    } else {
        props.input_text.to_string()
    };

    let input_border = if props.input_focused && can_send {
        t.accent
    } else {
        t.line_separator
    };

    let input_bar = div()
        .px_3()
        .py_2()
        .border_t_1()
        .border_color(rgb(t.line_separator))
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .id("live-chat-input")
                .flex_1()
                .px_2p5()
                .py_1p5()
                .rounded_sm()
                .bg(rgb(t.bg_button))
                .border_1()
                .border_color(rgb(input_border))
                .when(can_send, |el| el.cursor_text())
                .text_xs()
                .text_color(rgb(if props.input_text.is_empty() {
                    t.text_secondary
                } else {
                    t.text
                }))
                .overflow_hidden()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        cx.stop_propagation();
                        if can_send {
                            on_focus(this, LiveChatPanelAction::FocusInput, win, cx);
                        }
                    }),
                )
                .child(display_input),
        )
        .when(can_send, |el| {
            el.child(
                div()
                    .id("live-chat-send")
                    .px_2p5()
                    .py_1p5()
                    .rounded_sm()
                    .bg(rgb(t.bg_play))
                    .hover(|s| s.bg(rgb(t.bg_play_hover)))
                    .cursor_pointer()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.text))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, win, cx| {
                            cx.stop_propagation();
                            on_send(this, LiveChatPanelAction::SendMessage, win, cx);
                        }),
                    )
                    .child("Enviar"),
            )
        });

    div()
        .id("live-chat-panel")
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_this, _ev, _win, cx| {
                cx.stop_propagation();
            }),
        )
        .absolute()
        .top(px(16.0))
        .right(px(16.0))
        .bottom(px(bottom_offset))
        .w(px(330.0))
        .bg(rgba(with_alpha(t.bg_panel, 0xEB)))
        .border_1()
        .border_color(rgb(t.line_menu))
        .rounded_md()
        .shadow_lg()
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .px_3()
                .py_2p5()
                .border_b_1()
                .border_color(rgb(t.line_separator))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(t.text))
                                .child(format!("Chat · {platform_label}")),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(t.text_secondary))
                                .child(status_text),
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
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_0p5()
                                .px_1()
                                .py_0p5()
                                .rounded_sm()
                                .bg(rgb(t.bg_option))
                                .child(
                                    div()
                                        .id("live-chat-emote-minus")
                                        .w(px(18.0))
                                        .h(px(18.0))
                                        .rounded_sm()
                                        .bg(rgb(t.bg_button))
                                        .hover(|s| s.bg(rgb(t.bg_hover)))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_xs()
                                        .text_color(rgb(t.text_secondary))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, win, cx| {
                                                cx.stop_propagation();
                                                on_smaller(
                                                    this,
                                                    LiveChatPanelAction::SetEmoteSize(smaller_em),
                                                    win,
                                                    cx,
                                                );
                                            }),
                                        )
                                        .child("-"),
                                )
                                .child(
                                    div()
                                        .px_1()
                                        .text_xs()
                                        .text_color(rgb(t.text_time))
                                        .child(format!("{current_em}px")),
                                )
                                .child(
                                    div()
                                        .id("live-chat-emote-plus")
                                        .w(px(18.0))
                                        .h(px(18.0))
                                        .rounded_sm()
                                        .bg(rgb(t.bg_button))
                                        .hover(|s| s.bg(rgb(t.bg_hover)))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_xs()
                                        .text_color(rgb(t.text_secondary))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, win, cx| {
                                                cx.stop_propagation();
                                                on_bigger(
                                                    this,
                                                    LiveChatPanelAction::SetEmoteSize(bigger_em),
                                                    win,
                                                    cx,
                                                );
                                            }),
                                        )
                                        .child("+"),
                                ),
                        )
                        .when(
                            matches!(props.snapshot.status, ChatStatus::Error(_)),
                            |el| {
                                el.child(
                                    div()
                                        .id("live-chat-retry")
                                        .px_2()
                                        .py_1()
                                        .rounded_sm()
                                        .bg(rgb(t.bg_button))
                                        .hover(|s| s.bg(rgb(t.bg_hover)))
                                        .cursor_pointer()
                                        .text_xs()
                                        .text_color(rgb(t.accent))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, win, cx| {
                                                cx.stop_propagation();
                                                on_reconnect(
                                                    this,
                                                    LiveChatPanelAction::Reconnect,
                                                    win,
                                                    cx,
                                                );
                                            }),
                                        )
                                        .child("Reintentar"),
                                )
                            },
                        )
                        .child(
                            div()
                                .id("live-chat-close")
                                .w(px(24.0))
                                .h(px(24.0))
                                .rounded_sm()
                                .bg(rgb(t.bg_button))
                                .hover(|s| s.bg(rgb(t.bg_hover)))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .text_color(rgb(t.text_secondary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        cx.stop_propagation();
                                        on_close(this, LiveChatPanelAction::Close, win, cx);
                                    }),
                                )
                                .child("✕"),
                        ),
                ),
        )
        .child(messages_box)
        .child(input_bar)
        .into_any_element()
}
