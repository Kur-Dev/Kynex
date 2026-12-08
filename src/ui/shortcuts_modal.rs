use crate::config::AppConfig;
use crate::palette::{Theme, with_alpha};
use crate::ui::icons::{LucideIcon, lucide_icon};
use gpui::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutId {
    PlayPause,
    SeekForward,
    SeekBack,
    VolumeUp,
    VolumeDown,
    Mute,
    Fullscreen,
    NextTrack,
    PrevTrack,
}

impl ShortcutId {
    pub fn label(self) -> &'static str {
        match self {
            ShortcutId::PlayPause => "Pausar / Reanudar",
            ShortcutId::SeekForward => "Avanzar 10 segundos",
            ShortcutId::SeekBack => "Retroceder 10 segundos",
            ShortcutId::VolumeUp => "Subir volumen (+5%)",
            ShortcutId::VolumeDown => "Bajar volumen (-5%)",
            ShortcutId::Mute => "Silenciar / Activar audio",
            ShortcutId::Fullscreen => "Alternar pantalla completa",
            ShortcutId::NextTrack => "Siguiente en la lista",
            ShortcutId::PrevTrack => "Anterior en la lista",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutsConfig {
    pub play_pause: String,
    pub seek_forward: String,
    pub seek_back: String,
    pub vol_up: String,
    pub vol_down: String,
    pub mute: String,
    pub fullscreen: String,
    pub next_track: String,
    pub prev_track: String,
}

impl Default for ShortcutsConfig {
    fn default() -> Self {
        Self {
            play_pause: "space".to_string(),
            seek_forward: "right".to_string(),
            seek_back: "left".to_string(),
            vol_up: "up".to_string(),
            vol_down: "down".to_string(),
            mute: "m".to_string(),
            fullscreen: "f".to_string(),
            next_track: "n".to_string(),
            prev_track: "p".to_string(),
        }
    }
}

impl ShortcutsConfig {
    fn file_path() -> PathBuf {
        AppConfig::app_dir().join("shortcuts.json")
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

    pub fn reset_defaults(&mut self) {
        *self = Self::default();
        self.save();
    }

    pub fn key_for(&self, id: ShortcutId) -> &str {
        match id {
            ShortcutId::PlayPause => &self.play_pause,
            ShortcutId::SeekForward => &self.seek_forward,
            ShortcutId::SeekBack => &self.seek_back,
            ShortcutId::VolumeUp => &self.vol_up,
            ShortcutId::VolumeDown => &self.vol_down,
            ShortcutId::Mute => &self.mute,
            ShortcutId::Fullscreen => &self.fullscreen,
            ShortcutId::NextTrack => &self.next_track,
            ShortcutId::PrevTrack => &self.prev_track,
        }
    }

    pub fn action_for_key(&self, key: &str) -> Option<ShortcutId> {
        let k = key.to_ascii_lowercase();
        if k == self.play_pause {
            Some(ShortcutId::PlayPause)
        } else if k == self.seek_forward {
            Some(ShortcutId::SeekForward)
        } else if k == self.seek_back {
            Some(ShortcutId::SeekBack)
        } else if k == self.vol_up {
            Some(ShortcutId::VolumeUp)
        } else if k == self.vol_down {
            Some(ShortcutId::VolumeDown)
        } else if k == self.mute {
            Some(ShortcutId::Mute)
        } else if k == self.fullscreen {
            Some(ShortcutId::Fullscreen)
        } else if k == self.next_track || k == "pagedown" {
            Some(ShortcutId::NextTrack)
        } else if k == self.prev_track || k == "pageup" {
            Some(ShortcutId::PrevTrack)
        } else {
            None
        }
    }

    pub fn set_key(&mut self, id: ShortcutId, raw_key: &str) -> Result<(), String> {
        let clean = raw_key.trim().to_ascii_lowercase();
        if clean.is_empty() || clean == "escape" || clean == "enter" {
            return Err("Tecla reservada. Elegí otra tecla.".to_string());
        }
        let all = [
            ShortcutId::PlayPause,
            ShortcutId::SeekForward,
            ShortcutId::SeekBack,
            ShortcutId::VolumeUp,
            ShortcutId::VolumeDown,
            ShortcutId::Mute,
            ShortcutId::Fullscreen,
            ShortcutId::NextTrack,
            ShortcutId::PrevTrack,
        ];
        for other in all {
            if other != id && self.key_for(other) == clean {
                return Err(format!(
                    "«{}» ya está asignada a «{}».",
                    format_key_badge(&clean),
                    other.label()
                ));
            }
        }
        match id {
            ShortcutId::PlayPause => self.play_pause = clean,
            ShortcutId::SeekForward => self.seek_forward = clean,
            ShortcutId::SeekBack => self.seek_back = clean,
            ShortcutId::VolumeUp => self.vol_up = clean,
            ShortcutId::VolumeDown => self.vol_down = clean,
            ShortcutId::Mute => self.mute = clean,
            ShortcutId::Fullscreen => self.fullscreen = clean,
            ShortcutId::NextTrack => self.next_track = clean,
            ShortcutId::PrevTrack => self.prev_track = clean,
        }
        self.save();
        Ok(())
    }
}

pub fn format_key_badge(key: &str) -> String {
    match key.to_ascii_lowercase().as_str() {
        "space" => "Espacio".to_string(),
        "right" => "→".to_string(),
        "left" => "←".to_string(),
        "up" => "↑".to_string(),
        "down" => "↓".to_string(),
        "pagedown" => "AvPág".to_string(),
        "pageup" => "RePág".to_string(),
        "escape" => "Esc".to_string(),
        other => other.to_ascii_uppercase(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct ShortcutsModalState {
    pub open: bool,
    pub capturing: Option<ShortcutId>,
    pub feedback: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub enum ShortcutsModalAction {
    Close,
    StartCapture(ShortcutId),
    ResetDefaults,
}

impl ShortcutsModalState {
    pub fn open(&mut self) {
        self.open = true;
        self.capturing = None;
        self.feedback = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.capturing = None;
        self.feedback = None;
    }

    pub fn handle_key_down(&mut self, ev: &KeyDownEvent, cfg: &mut ShortcutsConfig) {
        let key = ev.keystroke.key.as_str();
        if let Some(target) = self.capturing {
            if key == "escape" {
                self.capturing = None;
                self.feedback = Some("Reasignación cancelada.".to_string());
                return;
            }
            if ev.keystroke.modifiers.control
                || ev.keystroke.modifiers.alt
                || ev.keystroke.modifiers.platform
            {
                self.feedback = Some("Usá una tecla simple sin Ctrl/Alt.".to_string());
                return;
            }
            match cfg.set_key(target, key) {
                Ok(()) => {
                    self.feedback = Some(format!(
                        "«{}» asignado a {}.",
                        target.label(),
                        format_key_badge(key)
                    ));
                    self.capturing = None;
                }
                Err(msg) => {
                    self.feedback = Some(msg);
                }
            }
            return;
        }

        if key == "escape" {
            self.close();
        }
    }
}

pub fn render_shortcuts_modal<V: 'static>(
    state: &ShortcutsModalState,
    cfg: &ShortcutsConfig,
    theme: &Theme,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, ShortcutsModalAction, &mut Window, &mut Context<V>) + 'static + Clone,
) -> AnyElement {
    let t = theme;
    let on_bg = on_action.clone();
    let on_close_x = on_action.clone();
    let on_close_btn = on_action.clone();
    let on_reset = on_action.clone();

    let mut content = div()
        .id("shortcuts-modal-scroll")
        .w_full()
        .h(px(390.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_3()
        .pr_1();

    content = content
        .child(render_section(
            "Reproducción y seek",
            vec![
                ShortcutRow::Editable(ShortcutId::PlayPause),
                ShortcutRow::Editable(ShortcutId::SeekForward),
                ShortcutRow::Editable(ShortcutId::SeekBack),
                ShortcutRow::Static("Doble clic", "Alternar pantalla completa sobre el video"),
            ],
            state,
            cfg,
            t,
            cx,
            on_action.clone(),
        ))
        .child(render_section(
            "Volumen y audio",
            vec![
                ShortcutRow::Editable(ShortcutId::VolumeUp),
                ShortcutRow::Editable(ShortcutId::VolumeDown),
                ShortcutRow::Editable(ShortcutId::Mute),
                ShortcutRow::Static("Rueda", "Subir o bajar volumen sobre el reproductor"),
            ],
            state,
            cfg,
            t,
            cx,
            on_action.clone(),
        ))
        .child(render_section(
            "Pantalla y ventana",
            vec![
                ShortcutRow::Editable(ShortcutId::Fullscreen),
                ShortcutRow::Static("Esc", "Cerrar menús o salir de pantalla completa"),
            ],
            state,
            cfg,
            t,
            cx,
            on_action.clone(),
        ))
        .child(render_section(
            "Lista de reproducción",
            vec![
                ShortcutRow::Editable(ShortcutId::NextTrack),
                ShortcutRow::Editable(ShortcutId::PrevTrack),
                ShortcutRow::Static("AvPág / RePág", "Siguiente / anterior en la lista"),
                ShortcutRow::Static("Panel Lista", "Permanece abierto al operar hasta cerrarlo"),
            ],
            state,
            cfg,
            t,
            cx,
            on_action.clone(),
        ))
        .child(render_section(
            "Subtítulos, streaming y acciones generales",
            vec![
                ShortcutRow::Static("Ctrl + U", "Abrir URL o Buscar (YouTube / Twitch / Kick)"),
                ShortcutRow::Static(
                    "Arrastrar",
                    "Cargar video, carpeta o subtítulo (.srt/.ass/.vtt)",
                ),
                ShortcutRow::Static(
                    "Clic derecho",
                    "Menú contextual (pistas, temas, chat, descarga)",
                ),
            ],
            state,
            cfg,
            t,
            cx,
            on_action,
        ));

    let status_banner = if let Some(ref msg) = state.feedback {
        div()
            .w_full()
            .px_2p5()
            .py_1p5()
            .rounded_sm()
            .bg(rgba(with_alpha(t.accent, 0x22)))
            .border_1()
            .border_color(rgb(t.accent))
            .text_xs()
            .text_color(rgb(t.accent))
            .child(msg.clone())
            .into_any_element()
    } else {
        div()
            .w_full()
            .text_xs()
            .text_color(rgb(t.text_secondary))
            .child("Hacé clic en cualquier tecla resaltada para reasignarla (Esc cancela).")
            .into_any_element()
    };

    div()
        .id("shortcuts-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(rgba(with_alpha(t.bg_root, 0xCC)))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev, win, cx| {
                on_bg(this, ShortcutsModalAction::Close, win, cx);
            }),
        )
        .child(
            div()
                .id("shortcuts-modal-card")
                .w(px(620.0))
                .max_h(px(580.0))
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
                                .child("Atajos de teclado"),
                        )
                        .child(
                            div()
                                .id("shortcuts-modal-close-x")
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
                                        on_close_x(this, ShortcutsModalAction::Close, win, cx);
                                    }),
                                )
                                .child(lucide_icon(LucideIcon::X, 14.0, t.text)),
                        ),
                )
                .child(status_banner)
                .child(content)
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .pt_1()
                        .child(
                            div()
                                .id("shortcuts-reset-btn")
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
                                        on_reset(
                                            this,
                                            ShortcutsModalAction::ResetDefaults,
                                            win,
                                            cx,
                                        );
                                    }),
                                )
                                .child(lucide_icon(LucideIcon::RotateCcw, 13.0, t.text))
                                .child("Restaurar por defecto"),
                        )
                        .child(
                            div()
                                .id("shortcuts-close-btn")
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
                                        on_close_btn(this, ShortcutsModalAction::Close, win, cx);
                                    }),
                                )
                                .child("Cerrar"),
                        ),
                ),
        )
        .into_any_element()
}

enum ShortcutRow {
    Editable(ShortcutId),
    Static(&'static str, &'static str),
}

fn render_section<V: 'static>(
    title: &'static str,
    rows: Vec<ShortcutRow>,
    state: &ShortcutsModalState,
    cfg: &ShortcutsConfig,
    t: &Theme,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, ShortcutsModalAction, &mut Window, &mut Context<V>) + 'static + Clone,
) -> AnyElement {
    let mut box_div = div()
        .w_full()
        .p_2p5()
        .rounded_md()
        .bg(rgb(t.bg_option))
        .border_1()
        .border_color(rgb(t.line_separator))
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(t.accent))
                .mb_0p5()
                .child(title),
        );

    for (idx, row) in rows.into_iter().enumerate() {
        match row {
            ShortcutRow::Editable(id) => {
                let capturing = state.capturing == Some(id);
                let badge = if capturing {
                    "Presioná una tecla…".to_string()
                } else {
                    format_key_badge(cfg.key_for(id))
                };
                let on_cap = on_action.clone();
                box_div = box_div.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .py_0p5()
                        .child(div().text_xs().text_color(rgb(t.text)).child(id.label()))
                        .child(
                            div()
                                .id(("shortcut-edit", id as usize))
                                .px_2p5()
                                .py_0p5()
                                .rounded_sm()
                                .cursor_pointer()
                                .bg(rgb(if capturing {
                                    t.bg_selected
                                } else {
                                    t.bg_button
                                }))
                                .hover(|s| s.bg(rgb(t.bg_hover)))
                                .border_1()
                                .border_color(rgb(if capturing {
                                    t.accent
                                } else {
                                    t.line_separator
                                }))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(if capturing { t.accent } else { t.text }))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        on_cap(
                                            this,
                                            ShortcutsModalAction::StartCapture(id),
                                            win,
                                            cx,
                                        );
                                    }),
                                )
                                .child(badge),
                        ),
                );
            }
            ShortcutRow::Static(key_label, desc) => {
                box_div = box_div.child(
                    div()
                        .id(("shortcut-static", (title.len() * 31) + idx))
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .py_0p5()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(t.text_secondary))
                                .child(desc),
                        )
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_sm()
                                .bg(rgb(t.bg_root))
                                .border_1()
                                .border_color(rgb(t.line_separator))
                                .text_xs()
                                .text_color(rgb(t.text_secondary))
                                .child(key_label),
                        ),
                );
            }
        }
    }

    box_div.into_any_element()
}
