use crate::palette::{Theme, format_hex, is_builtin_theme_id, parse_hex_str, with_alpha};
use crate::ui::controls_bar::CONTROLS_HEIGHT;
use crate::ui::icons::{LucideIcon, lucide_icon};
use gpui::{
    AnyElement, ClipboardItem, Context, FontWeight, KeyDownEvent, MouseButton, Window, div,
    prelude::*, px, rgb, rgba,
};
use std::borrow::Cow;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeColorRole {
    Accent,
    BgRoot,
    BgPanel,
    BgOption,
    BgButton,
    BgPlay,
    BgSelected,
    LineMenu,
    Text,
    TextSecondary,
}

impl ThemeColorRole {
    pub const ALL: &'static [ThemeColorRole] = &[
        ThemeColorRole::Accent,
        ThemeColorRole::BgRoot,
        ThemeColorRole::BgPanel,
        ThemeColorRole::BgOption,
        ThemeColorRole::BgButton,
        ThemeColorRole::BgPlay,
        ThemeColorRole::BgSelected,
        ThemeColorRole::LineMenu,
        ThemeColorRole::Text,
        ThemeColorRole::TextSecondary,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeColorRole::Accent => "Acento",
            ThemeColorRole::BgRoot => "Fondo raíz",
            ThemeColorRole::BgPanel => "Paneles",
            ThemeColorRole::BgOption => "Filas",
            ThemeColorRole::BgButton => "Botones",
            ThemeColorRole::BgPlay => "Play",
            ThemeColorRole::BgSelected => "Selección",
            ThemeColorRole::LineMenu => "Bordes",
            ThemeColorRole::Text => "Texto",
            ThemeColorRole::TextSecondary => "Secundario",
        }
    }

    pub fn get(self, theme: &Theme) -> u32 {
        match self {
            ThemeColorRole::Accent => theme.accent,
            ThemeColorRole::BgRoot => theme.bg_root,
            ThemeColorRole::BgPanel => theme.bg_panel,
            ThemeColorRole::BgOption => theme.bg_option,
            ThemeColorRole::BgButton => theme.bg_button,
            ThemeColorRole::BgPlay => theme.bg_play,
            ThemeColorRole::BgSelected => theme.bg_selected,
            ThemeColorRole::LineMenu => theme.line_menu,
            ThemeColorRole::Text => theme.text,
            ThemeColorRole::TextSecondary => theme.text_secondary,
        }
    }

    pub fn set(self, theme: &mut Theme, color: u32) {
        let rgb_val = color & 0x00FF_FFFF;
        match self {
            ThemeColorRole::Accent => theme.accent = rgb_val,
            ThemeColorRole::BgRoot => theme.bg_root = rgb_val,
            ThemeColorRole::BgPanel => theme.bg_panel = rgb_val,
            ThemeColorRole::BgOption => theme.bg_option = rgb_val,
            ThemeColorRole::BgButton => theme.bg_button = rgb_val,
            ThemeColorRole::BgPlay => theme.bg_play = rgb_val,
            ThemeColorRole::BgSelected => theme.bg_selected = rgb_val,
            ThemeColorRole::LineMenu => theme.line_menu = rgb_val,
            ThemeColorRole::Text => theme.text = rgb_val,
            ThemeColorRole::TextSecondary => theme.text_secondary = rgb_val,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ColorPickerMode {
    #[default]
    Oklch,
    Hsv,
    Rgb,
}

impl ColorPickerMode {
    pub fn label(self) -> &'static str {
        match self {
            ColorPickerMode::Oklch => "OKLCH",
            ColorPickerMode::Hsv => "HSV",
            ColorPickerMode::Rgb => "RGB",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ColorHarmony {
    #[default]
    Complementary,
    Analogous,
    Triadic,
    SplitComplementary,
}

impl ColorHarmony {
    pub const ALL: &'static [ColorHarmony] = &[
        ColorHarmony::Complementary,
        ColorHarmony::Analogous,
        ColorHarmony::Triadic,
        ColorHarmony::SplitComplementary,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ColorHarmony::Complementary => "Comp.",
            ColorHarmony::Analogous => "Anál.",
            ColorHarmony::Triadic => "Tríada",
            ColorHarmony::SplitComplementary => "Div.",
        }
    }

    pub fn offsets_deg(self) -> &'static [f32] {
        match self {
            ColorHarmony::Complementary => &[0.0, 180.0],
            ColorHarmony::Analogous => &[-30.0, 0.0, 30.0],
            ColorHarmony::Triadic => &[0.0, 120.0, 240.0],
            ColorHarmony::SplitComplementary => &[0.0, 150.0, 210.0],
        }
    }
}

#[derive(Clone, Debug)]
pub struct ThemeEditorState {
    pub open: bool,
    pub base_theme: Theme,
    pub draft: Theme,
    pub custom_themes: Vec<Theme>,
    pub is_creating_new: bool,
    pub name_input: String,
    pub name_focused: bool,
    pub selected_role: ThemeColorRole,
    pub picker_mode: ColorPickerMode,
    pub harmony: ColorHarmony,
    pub status_msg: Option<String>,
}

impl ThemeEditorState {
    pub fn new(initial: &Theme) -> Self {
        Self {
            open: false,
            base_theme: initial.clone(),
            draft: initial.clone(),
            custom_themes: Vec::new(),
            is_creating_new: is_builtin_theme_id(&initial.id),
            name_input: initial.name.to_string(),
            name_focused: false,
            selected_role: ThemeColorRole::Accent,
            picker_mode: ColorPickerMode::Oklch,
            harmony: ColorHarmony::Complementary,
            status_msg: None,
        }
    }

    pub fn open_with(&mut self, current: &Theme, custom_themes: Vec<Theme>) {
        self.base_theme = current.clone();
        self.draft = current.clone();
        self.custom_themes = custom_themes;
        self.is_creating_new = is_builtin_theme_id(&current.id);
        if self.is_creating_new {
            self.name_input = format!("{} (Personal)", current.name);
        } else {
            self.name_input = current.name.to_string();
        }
        self.name_focused = false;
        self.selected_role = ThemeColorRole::Accent;
        self.status_msg = None;
        self.open = true;
    }

    pub fn start_new_theme(&mut self) {
        self.is_creating_new = true;
        self.base_theme = self.draft.clone();
        self.name_input = "Nuevo tema".to_string();
        self.name_focused = true;
        self.status_msg =
            Some("Modo creación: editá el nombre y colores para crear un tema nuevo.".to_string());
    }

    pub fn close(&mut self) {
        self.open = false;
        self.name_focused = false;
        self.status_msg = None;
    }

    pub fn reset_draft(&mut self) {
        self.draft = self.base_theme.clone();
        self.status_msg = Some("Colores restablecidos".to_string());
    }

    pub fn randomize_palette(&mut self) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(1337);
        let hue = ((nanos % 360) as f32) + ((nanos >> 9) % 23) as f32 * 0.37;
        let hue = hue.rem_euclid(360.0);
        let sat_chroma = 0.14 + (((nanos >> 4) % 9) as f32) * 0.012;

        let bg_root = oklch_to_rgb(0.14, 0.02, hue);
        let bg_panel = oklch_to_rgb(0.18, 0.025, hue);
        let bg_option = oklch_to_rgb(0.22, 0.03, hue);
        let bg_button = oklch_to_rgb(0.26, 0.035, hue);
        let bg_add_sub = oklch_to_rgb(0.30, 0.04, hue);
        let bg_play = oklch_to_rgb(0.33, 0.05, hue);
        let bg_option_hover = oklch_to_rgb(0.35, 0.045, hue);
        let bg_selected = oklch_to_rgb(0.39, 0.055, hue);
        let bg_add_sub_hover = oklch_to_rgb(0.42, 0.05, hue);
        let bg_hover = oklch_to_rgb(0.44, 0.055, hue);
        let bg_play_hover = oklch_to_rgb(0.48, 0.06, hue);
        let line_separator = oklch_to_rgb(0.27, 0.04, hue);
        let line_bar = oklch_to_rgb(0.32, 0.045, hue);
        let line_menu = oklch_to_rgb(0.36, 0.05, hue);
        let accent = oklch_to_rgb(0.74, sat_chroma, hue);
        let text_secondary = oklch_to_rgb(0.68, 0.025, hue);
        let text_time = oklch_to_rgb(0.88, 0.015, hue);
        let text = 0xFFFFFF;

        self.draft.bg_root = bg_root;
        self.draft.bg_panel = bg_panel;
        self.draft.bg_option = bg_option;
        self.draft.bg_button = bg_button;
        self.draft.bg_add_sub = bg_add_sub;
        self.draft.bg_play = bg_play;
        self.draft.bg_option_hover = bg_option_hover;
        self.draft.bg_selected = bg_selected;
        self.draft.bg_add_sub_hover = bg_add_sub_hover;
        self.draft.bg_hover = bg_hover;
        self.draft.bg_play_hover = bg_play_hover;
        self.draft.line_separator = line_separator;
        self.draft.line_bar = line_bar;
        self.draft.line_menu = line_menu;
        self.draft.accent = accent;
        self.draft.text_secondary = text_secondary;
        self.draft.text_time = text_time;
        self.draft.text = text;
        self.status_msg = Some("Paleta oscura aleatoria generada".to_string());
    }

    pub fn build_save_theme(&self, existing_themes: &[Theme]) -> Theme {
        let clean_name = if self.name_input.trim().is_empty() {
            "Tema personalizado".to_string()
        } else {
            self.name_input.trim().to_string()
        };

        let target_id = if !self.is_creating_new && !is_builtin_theme_id(&self.base_theme.id) {
            self.base_theme.id.to_string()
        } else {
            let mut slug: String = clean_name
                .to_ascii_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            while slug.contains("__") {
                slug = slug.replace("__", "_");
            }
            let slug = slug.trim_matches('_').to_string();
            let base_slug = if slug.is_empty() {
                "custom_theme".to_string()
            } else {
                format!("custom_{slug}")
            };

            let mut candidate = base_slug.clone();
            let mut n = 2usize;
            while is_builtin_theme_id(&candidate)
                || existing_themes.iter().any(|t| t.id == candidate)
            {
                candidate = format!("{base_slug}_{n}");
                n += 1;
            }
            candidate
        };

        let mut out = self.draft.clone();
        out.id = Cow::Owned(target_id);
        out.name = Cow::Owned(clean_name);
        out
    }

    pub fn handle_key_down(&mut self, ev: &KeyDownEvent) -> bool {
        if !self.open || !self.name_focused {
            return false;
        }
        let key = ev.keystroke.key.as_str();
        let mods = &ev.keystroke.modifiers;
        let ctrl = mods.control || mods.platform;
        match key {
            "escape" | "enter" => {
                self.name_focused = false;
                true
            }
            "backspace" => {
                if ctrl {
                    self.name_input.clear();
                } else {
                    self.name_input.pop();
                }
                true
            }
            "space" => {
                if self.name_input.chars().count() < 36 {
                    self.name_input.push(' ');
                }
                true
            }
            _ => {
                if !ctrl {
                    if let Some(ch) = ev.keystroke.key_char.as_deref() {
                        if !ch.chars().any(|c| c.is_control())
                            && self.name_input.chars().count() < 36
                        {
                            self.name_input.push_str(ch);
                        }
                    }
                }
                true
            }
        }
    }
}

pub enum ThemeEditorAction {
    Close,
    NewTheme,
    SelectRole(ThemeColorRole),
    FocusName,
    SetPickerMode(ColorPickerMode),
    SetHarmony(ColorHarmony),
    Randomize,
    LoadCustom(String),
    DeleteCustom(String),
    SetChannel { channel: u8, value: u8 },
    AdjustChannel { channel: u8, delta: i16 },
    ApplyColor(u32),
    PasteHex,
    CopyHex,
    Reset,
    SaveAndApply,
}

const PRESET_SWATCHES: &[u32] = &[
    0x9C74FF, 0xC084FC, 0xF472B6, 0xFF4D5E, 0xFB923C, 0xFBBF24, 0x34D399, 0x22D3EE, 0x60A5FA,
    0xFFFFFF, 0x8A8794, 0x0F0E13,
];

fn split_rgb(color: u32) -> (u8, u8, u8) {
    let r = ((color >> 16) & 0xFF) as u8;
    let g = ((color >> 8) & 0xFF) as u8;
    let b = (color & 0xFF) as u8;
    (r, g, b)
}

fn join_rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

fn rgb_to_hsv(color: u32) -> (f32, f32, f32) {
    let (ru, gu, bu) = split_rgb(color);
    let r = ru as f32 / 255.0;
    let g = gu as f32 / 255.0;
    let b = bu as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d < 1e-6 {
        0.0
    } else if (max - r).abs() < 1e-6 {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if (max - g).abs() < 1e-6 {
        60.0 * (((b - r) / d) + 2.0)
    } else {
        60.0 * (((r - g) / d) + 4.0)
    };
    let s = if max < 1e-6 { 0.0 } else { d / max };
    (h.rem_euclid(360.0), s, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> u32 {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = match h as u32 / 60 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let r = ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    let g = ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    let b = ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    join_rgb(r, g, b)
}

fn srgb_to_linear(c: u8) -> f32 {
    let v = c as f32 / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(v: f32) -> u8 {
    let clamped = v.clamp(0.0, 1.0);
    let srgb = if clamped <= 0.0031308 {
        12.92 * clamped
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (srgb * 255.0).round().clamp(0.0, 255.0) as u8
}

fn rgb_to_oklch(color: u32) -> (f32, f32, f32) {
    let (ru, gu, bu) = split_rgb(color);
    let r = srgb_to_linear(ru);
    let g = srgb_to_linear(gu);
    let b = srgb_to_linear(bu);

    let l = (0.41222147 * r + 0.53633255 * g + 0.05144599 * b).cbrt();
    let m = (0.21190350 * r + 0.68069955 * g + 0.10739696 * b).cbrt();
    let s = (0.08830246 * r + 0.28171884 * g + 0.62997870 * b).cbrt();

    let ok_l = 0.21045426 * l + 0.79361779 * m - 0.00407205 * s;
    let ok_a = 1.97799850 * l - 2.42859220 * m + 0.45059371 * s;
    let ok_b = 0.02590404 * l + 0.78277177 * m - 0.80867577 * s;

    let c = (ok_a * ok_a + ok_b * ok_b).sqrt();
    let h = if c < 1e-5 {
        0.0
    } else {
        ok_b.atan2(ok_a).to_degrees().rem_euclid(360.0)
    };
    (ok_l.clamp(0.0, 1.0), c.clamp(0.0, 0.37), h)
}

fn oklch_to_rgb(ok_l: f32, ok_c: f32, ok_h_deg: f32) -> u32 {
    let l_val = ok_l.clamp(0.0, 1.0);
    let c_val = ok_c.clamp(0.0, 0.37);
    let rad = ok_h_deg.to_radians();
    let a = c_val * rad.cos();
    let b = c_val * rad.sin();

    let l_ = l_val + 0.39633778 * a + 0.21580376 * b;
    let m_ = l_val - 0.10556135 * a - 0.06385417 * b;
    let s_ = l_val - 0.08948418 * a - 1.29148555 * b;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    let r = 4.07674166 * l - 3.30771159 * m + 0.23096993 * s;
    let g = -1.26843800 * l + 2.60975740 * m - 0.34131940 * s;
    let bl = -0.00419609 * l - 0.70341861 * m + 1.70761470 * s;

    join_rgb(linear_to_srgb(r), linear_to_srgb(g), linear_to_srgb(bl))
}

fn relative_luminance(color: u32) -> f32 {
    let (r, g, b) = split_rgb(color);
    0.2126 * srgb_to_linear(r) + 0.7152 * srgb_to_linear(g) + 0.0722 * srgb_to_linear(b)
}

fn contrast_ratio(fg: u32, bg: u32) -> f32 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn wcag_badge(ratio: f32) -> (&'static str, u32) {
    if ratio >= 7.0 {
        ("AAA", 0x34D399)
    } else if ratio >= 4.5 {
        ("AA", 0x60A5FA)
    } else if ratio >= 3.0 {
        ("AA+", 0xFBBF24)
    } else {
        ("Bajo", 0xFF4D5E)
    }
}

fn render_channel_bar<V: 'static>(
    channel_idx: u8,
    label: &str,
    value: u8,
    fill_color: u32,
    theme: &Theme,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, ThemeEditorAction, &mut Window, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let mut segs = div().flex_1().flex().flex_row().items_center().gap_0p5();
    for step in 0..16u8 {
        let step_val = if step == 15 { 255 } else { step * 17 };
        let active = value >= step_val && (value > 0 || step == 0);
        let on_seg = on_action.clone();
        segs = segs.child(
            div()
                .id(("te-seg", (channel_idx as u64) * 32 + step as u64))
                .flex_1()
                .h(px(12.0))
                .rounded(px(2.0))
                .cursor_pointer()
                .bg(rgb(if active { fill_color } else { theme.bg_button }))
                .hover(|s| s.opacity(0.85))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        cx.stop_propagation();
                        on_seg(
                            this,
                            ThemeEditorAction::SetChannel {
                                channel: channel_idx,
                                value: step_val,
                            },
                            win,
                            cx,
                        );
                    }),
                ),
        );
    }

    let on_m16 = on_action.clone();
    let on_m4 = on_action.clone();
    let on_p4 = on_action.clone();
    let on_p16 = on_action;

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
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme.text))
                        .child(format!("{label}: {value}")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .id(("te-m16", channel_idx as u64))
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .cursor_pointer()
                                .text_xs()
                                .text_color(rgb(theme.text_secondary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        cx.stop_propagation();
                                        on_m16(
                                            this,
                                            ThemeEditorAction::AdjustChannel {
                                                channel: channel_idx,
                                                delta: -16,
                                            },
                                            win,
                                            cx,
                                        );
                                    }),
                                )
                                .child("-16"),
                        )
                        .child(
                            div()
                                .id(("te-m4", channel_idx as u64))
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .cursor_pointer()
                                .text_xs()
                                .text_color(rgb(theme.text_secondary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        cx.stop_propagation();
                                        on_m4(
                                            this,
                                            ThemeEditorAction::AdjustChannel {
                                                channel: channel_idx,
                                                delta: -4,
                                            },
                                            win,
                                            cx,
                                        );
                                    }),
                                )
                                .child("-4"),
                        )
                        .child(
                            div()
                                .id(("te-p4", channel_idx as u64))
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .cursor_pointer()
                                .text_xs()
                                .text_color(rgb(theme.text_secondary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        cx.stop_propagation();
                                        on_p4(
                                            this,
                                            ThemeEditorAction::AdjustChannel {
                                                channel: channel_idx,
                                                delta: 4,
                                            },
                                            win,
                                            cx,
                                        );
                                    }),
                                )
                                .child("+4"),
                        )
                        .child(
                            div()
                                .id(("te-p16", channel_idx as u64))
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .cursor_pointer()
                                .text_xs()
                                .text_color(rgb(theme.text_secondary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        cx.stop_propagation();
                                        on_p16(
                                            this,
                                            ThemeEditorAction::AdjustChannel {
                                                channel: channel_idx,
                                                delta: 16,
                                            },
                                            win,
                                            cx,
                                        );
                                    }),
                                )
                                .child("+16"),
                        ),
                ),
        )
        .child(segs)
        .into_any_element()
}

fn render_color_ramp<V: 'static>(
    id_prefix: &'static str,
    title: &str,
    colors: Vec<u32>,
    active_idx: usize,
    theme: &Theme,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, ThemeEditorAction, &mut Window, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let mut row = div().flex_1().flex().flex_row().items_center().gap_0p5();
    for (idx, col) in colors.into_iter().enumerate() {
        let on_pick = on_action.clone();
        let is_cur = idx == active_idx;
        row = row.child(
            div()
                .id((id_prefix, idx as u64))
                .flex_1()
                .h(px(14.0))
                .rounded(px(2.0))
                .cursor_pointer()
                .bg(rgb(col))
                .border_1()
                .border_color(rgb(if is_cur {
                    theme.text
                } else {
                    theme.line_separator
                }))
                .hover(|s| s.opacity(0.85))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        cx.stop_propagation();
                        on_pick(this, ThemeEditorAction::ApplyColor(col), win, cx);
                    }),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
                .text_xs()
                .text_color(rgb(theme.text_secondary))
                .child(title.to_string()),
        )
        .child(row)
        .into_any_element()
}

pub fn render_theme_editor<V: 'static>(
    state: &ThemeEditorState,
    show_bar: bool,
    theme: &Theme,
    cx: &mut Context<V>,
    on_action: impl Fn(&mut V, ThemeEditorAction, &mut Window, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let bottom_offset = if show_bar { CONTROLS_HEIGHT } else { 0.0 };
    let current_color = state.selected_role.get(&state.draft);
    let (r, g, b) = split_rgb(current_color);

    let on_close = on_action.clone();
    let on_new = on_action.clone();
    let on_focus_name = on_action.clone();
    let on_rand = on_action.clone();
    let on_paste = on_action.clone();
    let on_copy = on_action.clone();
    let on_reset = on_action.clone();
    let on_cancel = on_action.clone();
    let on_save = on_action.clone();

    // Lista de temas personalizados (Editar / Eliminar)
    let mut custom_list_el = div().flex().flex_row().flex_wrap().gap_1();
    if state.custom_themes.is_empty() {
        custom_list_el = custom_list_el.child(
            div()
                .text_xs()
                .text_color(rgb(theme.text_secondary))
                .child("Sin temas personalizados guardados"),
        );
    } else {
        for (idx, ct) in state.custom_themes.iter().enumerate() {
            let ct_id_load = ct.id.to_string();
            let ct_id_del = ct.id.to_string();
            let is_editing = !state.is_creating_new && state.base_theme.id == ct.id;
            let on_load = on_action.clone();
            let on_del = on_action.clone();
            custom_list_el = custom_list_el.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_1p5()
                    .py_0p5()
                    .rounded_sm()
                    .bg(rgb(if is_editing {
                        theme.bg_selected
                    } else {
                        theme.bg_button
                    }))
                    .border_1()
                    .border_color(rgb(if is_editing {
                        theme.accent
                    } else {
                        theme.line_separator
                    }))
                    .child(
                        div()
                            .id(("te-custom-load", idx as u64))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    cx.stop_propagation();
                                    on_load(
                                        this,
                                        ThemeEditorAction::LoadCustom(ct_id_load.clone()),
                                        win,
                                        cx,
                                    );
                                }),
                            )
                            .child(
                                div()
                                    .w(px(8.0))
                                    .h(px(8.0))
                                    .rounded_full()
                                    .bg(rgb(ct.accent)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(theme.text))
                                    .child(ct.name.to_string()),
                            ),
                    )
                    .child(
                        div()
                            .id(("te-custom-del", idx as u64))
                            .px_1()
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(theme.bg_hover)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, win, cx| {
                                    cx.stop_propagation();
                                    on_del(
                                        this,
                                        ThemeEditorAction::DeleteCustom(ct_id_del.clone()),
                                        win,
                                        cx,
                                    );
                                }),
                            )
                            .child(lucide_icon(LucideIcon::Trash2, 11.0, theme.text_secondary)),
                    ),
            );
        }
    }

    // Roles
    let mut roles_grid = div().flex().flex_row().flex_wrap().gap_1();
    for (idx, role) in ThemeColorRole::ALL.iter().enumerate() {
        let is_selected = *role == state.selected_role;
        let col = role.get(&state.draft);
        let on_sel = on_action.clone();
        let role_val = *role;
        roles_grid = roles_grid.child(
            div()
                .id(("te-role", idx as u64))
                .px_1p5()
                .py_0p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .bg(rgb(if is_selected {
                    theme.bg_selected
                } else {
                    theme.bg_option
                }))
                .border_1()
                .border_color(rgb(if is_selected {
                    theme.accent
                } else {
                    theme.line_separator
                }))
                .hover(|s| s.bg(rgb(theme.bg_option_hover)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        cx.stop_propagation();
                        on_sel(this, ThemeEditorAction::SelectRole(role_val), win, cx);
                    }),
                )
                .child(
                    div()
                        .w(px(10.0))
                        .h(px(10.0))
                        .rounded(px(2.0))
                        .bg(rgb(col))
                        .border_1()
                        .border_color(rgb(theme.line_menu)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.text))
                        .child(role.label()),
                ),
        );
    }

    // Tabs de modo de color (OKLCH / HSV / RGB)
    let mut mode_tabs = div().flex().flex_row().items_center().gap_1();
    for (idx, mode) in [
        ColorPickerMode::Oklch,
        ColorPickerMode::Hsv,
        ColorPickerMode::Rgb,
    ]
    .into_iter()
    .enumerate()
    {
        let active = state.picker_mode == mode;
        let on_mode = on_action.clone();
        mode_tabs = mode_tabs.child(
            div()
                .id(("te-mode", idx as u64))
                .px_2()
                .py_0p5()
                .rounded_sm()
                .cursor_pointer()
                .bg(rgb(if active {
                    theme.bg_selected
                } else {
                    theme.bg_button
                }))
                .border_1()
                .border_color(rgb(if active {
                    theme.accent
                } else {
                    theme.line_separator
                }))
                .text_xs()
                .text_color(rgb(if active {
                    theme.text
                } else {
                    theme.text_secondary
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        cx.stop_propagation();
                        on_mode(this, ThemeEditorAction::SetPickerMode(mode), win, cx);
                    }),
                )
                .child(mode.label()),
        );
    }

    // Sliders según modo
    let picker_controls: AnyElement = match state.picker_mode {
        ColorPickerMode::Rgb => div()
            .flex()
            .flex_col()
            .gap_1()
            .child(render_channel_bar(
                0,
                "R",
                r,
                0xEF4444,
                theme,
                cx,
                on_action.clone(),
            ))
            .child(render_channel_bar(
                1,
                "G",
                g,
                0x22C55E,
                theme,
                cx,
                on_action.clone(),
            ))
            .child(render_channel_bar(
                2,
                "B",
                b,
                0x3B82F6,
                theme,
                cx,
                on_action.clone(),
            ))
            .into_any_element(),
        ColorPickerMode::Hsv => {
            let (h, s, v) = rgb_to_hsv(current_color);
            let steps = 16usize;
            let h_colors: Vec<u32> = (0..steps)
                .map(|i| hsv_to_rgb((i as f32 / steps as f32) * 360.0, s.max(0.25), v.max(0.35)))
                .collect();
            let s_colors: Vec<u32> = (0..steps)
                .map(|i| hsv_to_rgb(h, i as f32 / (steps - 1) as f32, v.max(0.25)))
                .collect();
            let v_colors: Vec<u32> = (0..steps)
                .map(|i| hsv_to_rgb(h, s, i as f32 / (steps - 1) as f32))
                .collect();
            let h_idx = ((h / 360.0) * steps as f32).round() as usize % steps;
            let s_idx = (s * (steps - 1) as f32).round() as usize;
            let v_idx = (v * (steps - 1) as f32).round() as usize;
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(render_color_ramp(
                    "te-hsv-h",
                    &format!("Matiz (H): {:.0}°", h),
                    h_colors,
                    h_idx,
                    theme,
                    cx,
                    on_action.clone(),
                ))
                .child(render_color_ramp(
                    "te-hsv-s",
                    &format!("Saturación (S): {:.0}%", s * 100.0),
                    s_colors,
                    s_idx,
                    theme,
                    cx,
                    on_action.clone(),
                ))
                .child(render_color_ramp(
                    "te-hsv-v",
                    &format!("Brillo (V): {:.0}%", v * 100.0),
                    v_colors,
                    v_idx,
                    theme,
                    cx,
                    on_action.clone(),
                ))
                .into_any_element()
        }
        ColorPickerMode::Oklch => {
            let (l, c, h) = rgb_to_oklch(current_color);
            let steps = 16usize;
            let l_colors: Vec<u32> = (0..steps)
                .map(|i| oklch_to_rgb(0.08 + (i as f32 / (steps - 1) as f32) * 0.88, c, h))
                .collect();
            let c_colors: Vec<u32> = (0..steps)
                .map(|i| oklch_to_rgb(l.max(0.35), (i as f32 / (steps - 1) as f32) * 0.30, h))
                .collect();
            let h_colors: Vec<u32> = (0..steps)
                .map(|i| {
                    oklch_to_rgb(
                        l.clamp(0.35, 0.82),
                        c.max(0.10),
                        (i as f32 / steps as f32) * 360.0,
                    )
                })
                .collect();
            let l_idx = (((l - 0.08) / 0.88).clamp(0.0, 1.0) * (steps - 1) as f32).round() as usize;
            let c_idx = ((c / 0.30).clamp(0.0, 1.0) * (steps - 1) as f32).round() as usize;
            let h_idx = ((h / 360.0) * steps as f32).round() as usize % steps;
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(render_color_ramp(
                    "te-ok-l",
                    &format!("Luminosidad (L): {:.0}%", l * 100.0),
                    l_colors,
                    l_idx,
                    theme,
                    cx,
                    on_action.clone(),
                ))
                .child(render_color_ramp(
                    "te-ok-c",
                    &format!("Croma (C): {:.2}", c),
                    c_colors,
                    c_idx,
                    theme,
                    cx,
                    on_action.clone(),
                ))
                .child(render_color_ramp(
                    "te-ok-h",
                    &format!("Tono (H): {:.0}°", h),
                    h_colors,
                    h_idx,
                    theme,
                    cx,
                    on_action.clone(),
                ))
                .into_any_element()
        }
    };

    // Armonías cromáticas
    let (base_l, base_c, base_h) = rgb_to_oklch(current_color);
    let mut harmony_tabs = div().flex().flex_row().items_center().gap_1();
    for (idx, h_kind) in ColorHarmony::ALL.iter().enumerate() {
        let active = state.harmony == *h_kind;
        let on_h = on_action.clone();
        let kind_val = *h_kind;
        harmony_tabs = harmony_tabs.child(
            div()
                .id(("te-harm-tab", idx as u64))
                .px_1p5()
                .py_0p5()
                .rounded_sm()
                .cursor_pointer()
                .bg(rgb(if active {
                    theme.bg_selected
                } else {
                    theme.bg_button
                }))
                .text_xs()
                .text_color(rgb(if active {
                    theme.accent
                } else {
                    theme.text_secondary
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        cx.stop_propagation();
                        on_h(this, ThemeEditorAction::SetHarmony(kind_val), win, cx);
                    }),
                )
                .child(h_kind.label()),
        );
    }

    let mut harmony_swatches = div().flex().flex_row().items_center().gap_1();
    for (idx, offset) in state.harmony.offsets_deg().iter().enumerate() {
        let col = oklch_to_rgb(
            base_l.clamp(0.28, 0.82),
            base_c.max(0.08),
            (base_h + *offset).rem_euclid(360.0),
        );
        let on_hs = on_action.clone();
        harmony_swatches = harmony_swatches.child(
            div()
                .id(("te-harm-sw", idx as u64))
                .w(px(18.0))
                .h(px(18.0))
                .rounded(px(4.0))
                .cursor_pointer()
                .bg(rgb(col))
                .border_1()
                .border_color(rgb(theme.line_menu))
                .hover(|s| s.opacity(0.85))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        cx.stop_propagation();
                        on_hs(this, ThemeEditorAction::ApplyColor(col), win, cx);
                    }),
                ),
        );
    }

    // Colores rápidos
    let mut swatches_row = div().flex().flex_row().flex_wrap().gap_1();
    for (idx, &sw) in PRESET_SWATCHES.iter().enumerate() {
        let on_sw = on_action.clone();
        swatches_row = swatches_row.child(
            div()
                .id(("te-swatch", idx as u64))
                .w(px(18.0))
                .h(px(18.0))
                .rounded(px(4.0))
                .cursor_pointer()
                .bg(rgb(sw))
                .border_1()
                .border_color(rgb(if sw == current_color {
                    theme.accent
                } else {
                    theme.line_menu
                }))
                .hover(|s| s.opacity(0.85))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, win, cx| {
                        cx.stop_propagation();
                        on_sw(this, ThemeEditorAction::ApplyColor(sw), win, cx);
                    }),
                ),
        );
    }

    // Indicador WCAG de contraste
    let text_ratio = contrast_ratio(state.draft.text, state.draft.bg_panel);
    let accent_ratio = contrast_ratio(state.draft.accent, state.draft.bg_panel);
    let (text_grade, text_grade_col) = wcag_badge(text_ratio);
    let (accent_grade, accent_grade_col) = wcag_badge(accent_ratio);

    let display_name = if state.name_focused {
        format!("{}|", state.name_input)
    } else if state.name_input.is_empty() {
        "Nombre del tema…".to_string()
    } else {
        state.name_input.clone()
    };

    div()
        .id("theme-editor-panel")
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
        .top(px(12.0))
        .right(px(12.0))
        .bottom(px(bottom_offset + 10.0))
        .w(px(384.0))
        .bg(rgba(with_alpha(theme.bg_panel, 0xF5)))
        .border_1()
        .border_color(rgb(theme.line_menu))
        .rounded_md()
        .shadow_lg()
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(rgb(theme.line_separator))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme.accent))
                                .child("PERSONALIZAR APARIENCIA"),
                        )
                        .child(div().text_xs().text_color(rgb(theme.text_secondary)).child(
                            if state.is_creating_new {
                                "Creando tema nuevo · Vista previa en vivo"
                            } else {
                                "Editando tema personalizado · Vista previa en vivo"
                            },
                        )),
                )
                .child(
                    div()
                        .id("te-close")
                        .w(px(24.0))
                        .h(px(24.0))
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
                                on_close(this, ThemeEditorAction::Close, win, cx);
                            }),
                        )
                        .child(lucide_icon(LucideIcon::X, 12.0, theme.text_secondary)),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .p_2p5()
                .flex()
                .flex_col()
                .gap_2()
                .overflow_hidden()
                // Sección Crear / Editar / Eliminar temas personalizados
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(theme.text_secondary))
                                        .child("Mis temas personalizados"),
                                )
                                .child(
                                    div()
                                        .id("te-new-theme")
                                        .px_2()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(rgb(theme.bg_add_sub))
                                        .hover(|s| s.bg(rgb(theme.bg_add_sub_hover)))
                                        .cursor_pointer()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(theme.accent))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, win, cx| {
                                                cx.stop_propagation();
                                                on_new(this, ThemeEditorAction::NewTheme, win, cx);
                                            }),
                                        )
                                        .child("+ Nuevo tema"),
                                ),
                        )
                        .child(custom_list_el),
                )
                // Nombre del tema
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .id("te-name-input")
                                .flex_1()
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .cursor_text()
                                .bg(rgb(theme.bg_button))
                                .border_1()
                                .border_color(rgb(if state.name_focused {
                                    theme.accent
                                } else {
                                    theme.line_separator
                                }))
                                .text_xs()
                                .text_color(rgb(theme.text))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        cx.stop_propagation();
                                        on_focus_name(this, ThemeEditorAction::FocusName, win, cx);
                                    }),
                                )
                                .child(display_name),
                        )
                        .child(
                            div()
                                .id("te-randomize")
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .cursor_pointer()
                                .text_xs()
                                .text_color(rgb(theme.accent))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        cx.stop_propagation();
                                        on_rand(this, ThemeEditorAction::Randomize, win, cx);
                                    }),
                                )
                                .child("Aleatorio"),
                        ),
                )
                // Roles
                .child(roles_grid)
                // Selector de color + WCAG + modos + armonías
                .child(
                    div()
                        .p_2()
                        .rounded_md()
                        .bg(rgb(theme.bg_option))
                        .border_1()
                        .border_color(rgb(theme.line_separator))
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .w(px(16.0))
                                                .h(px(16.0))
                                                .rounded(px(4.0))
                                                .bg(rgb(current_color))
                                                .border_1()
                                                .border_color(rgb(theme.line_menu)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(theme.text))
                                                .child(format!(
                                                    "{} · {}",
                                                    state.selected_role.label(),
                                                    format_hex(current_color)
                                                )),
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
                                                .id("te-copy-hex")
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded_sm()
                                                .bg(rgb(theme.bg_button))
                                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                                .cursor_pointer()
                                                .text_xs()
                                                .text_color(rgb(theme.text_secondary))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _ev, win, cx| {
                                                        cx.stop_propagation();
                                                        on_copy(
                                                            this,
                                                            ThemeEditorAction::CopyHex,
                                                            win,
                                                            cx,
                                                        );
                                                    }),
                                                )
                                                .child("Copiar"),
                                        )
                                        .child(
                                            div()
                                                .id("te-paste-hex")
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
                                                    cx.listener(move |this, _ev, win, cx| {
                                                        cx.stop_propagation();
                                                        on_paste(
                                                            this,
                                                            ThemeEditorAction::PasteHex,
                                                            win,
                                                            cx,
                                                        );
                                                    }),
                                                )
                                                .child("Pegar HEX"),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(mode_tabs)
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap_1p5()
                                        .text_xs()
                                        .child(div().text_color(rgb(text_grade_col)).child(
                                            format!("Txt {:.1} ({})", text_ratio, text_grade),
                                        ))
                                        .child(div().text_color(rgb(accent_grade_col)).child(
                                            format!("Acc {:.1} ({})", accent_ratio, accent_grade),
                                        )),
                                ),
                        )
                        .child(picker_controls)
                        .child(
                            div()
                                .pt_0p5()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(harmony_tabs)
                                .child(harmony_swatches),
                        ),
                )
                // Colores rápidos
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(theme.text_secondary))
                                .child("Rápidos"),
                        )
                        .child(swatches_row),
                )
                .when_some(state.status_msg.clone(), |d, msg| {
                    d.child(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded_sm()
                            .bg(rgb(theme.bg_option))
                            .text_xs()
                            .text_color(rgb(theme.accent))
                            .child(msg),
                    )
                }),
        )
        .child(
            div()
                .px_3()
                .py_2()
                .border_t_1()
                .border_color(rgb(theme.line_separator))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .id("te-reset")
                        .px_2p5()
                        .py_1()
                        .rounded_sm()
                        .bg(rgb(theme.bg_button))
                        .hover(|s| s.bg(rgb(theme.bg_hover)))
                        .cursor_pointer()
                        .text_xs()
                        .text_color(rgb(theme.text_secondary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, win, cx| {
                                cx.stop_propagation();
                                on_reset(this, ThemeEditorAction::Reset, win, cx);
                            }),
                        )
                        .child("Restablecer"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .id("te-cancel")
                                .px_2p5()
                                .py_1()
                                .rounded_sm()
                                .bg(rgb(theme.bg_button))
                                .hover(|s| s.bg(rgb(theme.bg_hover)))
                                .cursor_pointer()
                                .text_xs()
                                .text_color(rgb(theme.text_secondary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, win, cx| {
                                        cx.stop_propagation();
                                        on_cancel(this, ThemeEditorAction::Close, win, cx);
                                    }),
                                )
                                .child("Cancelar"),
                        )
                        .child(
                            div()
                                .id("te-save")
                                .px_3()
                                .py_1()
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
                                        on_save(this, ThemeEditorAction::SaveAndApply, win, cx);
                                    }),
                                )
                                .child(if state.is_creating_new {
                                    "Crear y aplicar"
                                } else {
                                    "Guardar y aplicar"
                                }),
                        ),
                ),
        )
        .into_any_element()
}

pub fn read_clipboard_hex<V>(cx: &mut Context<V>) -> Option<u32> {
    let text = cx.read_from_clipboard()?.text()?;
    parse_hex_str(&text)
}

pub fn write_clipboard_hex<V>(color: u32, cx: &mut Context<V>) {
    cx.write_to_clipboard(ClipboardItem::new_string(format_hex(color)));
}
