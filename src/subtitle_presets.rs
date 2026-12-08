use crate::mpv_engine::MpvEngine;

#[derive(Clone, Copy, Debug)]
pub struct SubtitleColorPreset {
    pub label: &'static str,
    pub hex_rgb: &'static str,
    pub preview_rgb: u32,
}

pub const COLOR_PRESETS: [SubtitleColorPreset; 11] = [
    SubtitleColorPreset {
        label: "Blanco",
        hex_rgb: "#FFFFFF",
        preview_rgb: 0xFFFFFF,
    },
    SubtitleColorPreset {
        label: "Marfil",
        hex_rgb: "#F5EED8",
        preview_rgb: 0xF5EED8,
    },
    SubtitleColorPreset {
        label: "Crema",
        hex_rgb: "#FFEAB6",
        preview_rgb: 0xFFEAB6,
    },
    SubtitleColorPreset {
        label: "Ámbar",
        hex_rgb: "#FFD166",
        preview_rgb: 0xFFD166,
    },
    SubtitleColorPreset {
        label: "Durazno",
        hex_rgb: "#FFC8A2",
        preview_rgb: 0xFFC8A2,
    },
    SubtitleColorPreset {
        label: "Coral",
        hex_rgb: "#FFADA6",
        preview_rgb: 0xFFADA6,
    },
    SubtitleColorPreset {
        label: "Rojo",
        hex_rgb: "#FF6B6B",
        preview_rgb: 0xFF6B6B,
    },
    SubtitleColorPreset {
        label: "Menta",
        hex_rgb: "#B8F2D6",
        preview_rgb: 0xB8F2D6,
    },
    SubtitleColorPreset {
        label: "Celeste",
        hex_rgb: "#AEE4FF",
        preview_rgb: 0xAEE4FF,
    },
    SubtitleColorPreset {
        label: "Lavanda",
        hex_rgb: "#D8C8FF",
        preview_rgb: 0xD8C8FF,
    },
    SubtitleColorPreset {
        label: "Gris",
        hex_rgb: "#B8BFC9",
        preview_rgb: 0xB8BFC9,
    },
];

pub fn apply_color_to_engine(engine: &MpvEngine, hex_rgb: &str, text_opacity: u8) {
    let clean = hex_rgb.trim().trim_start_matches('#');
    let rgb_part = if clean.len() == 6 { clean } else { "FFFFFF" };
    let alpha: u8 = match text_opacity {
        100 => 0xFF,
        85 => 0xD9,
        70 => 0xB3,
        _ => ((text_opacity.clamp(10, 100) as f32 / 100.0) * 255.0).round() as u8,
    };

    engine.set_property_str("sub-color", &format!("#{alpha:02X}{rgb_part}"));
    engine.set_property_str("sub-border-color", "#E6000000");
    engine.set_property_str("sub-shadow-color", "#B3000000");
}
