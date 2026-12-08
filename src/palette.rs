// ============================================================
// palette.rs
//
// Define los 8 temas oscuros integrados de Kynex con sus 18
// roles de color exactos, el color común de error (0xFBBF24),
// y la carga/validación/guardado/borrado de temas personalizados
// en JSON desde %APPDATA%\Kynex\themes\.
// ============================================================

use serde_json::{Map, Value};
use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};

/// Color común de error (ámbar) para todos los temas.
pub const ERROR: u32 = 0xFBBF24;

/// Convierte un color RGB (0xRRGGBB) a RGBA (0xRRGGBBAA) con el alfa indicado.
pub const fn with_alpha(rgb: u32, alpha: u8) -> u32 {
    (rgb << 8) | (alpha as u32)
}

/// Formatea un color `0xRRGGBB` como `#RRGGBB`.
pub fn format_hex(color: u32) -> String {
    format!("#{:06X}", color & 0x00FF_FFFF)
}

/// Parsea un string `#RRGGBB` o `RRGGBB` a `0xRRGGBB`.
pub fn parse_hex_str(raw: &str) -> Option<u32> {
    let s = raw.trim();
    let hex = s.strip_prefix('#').unwrap_or(s);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

/// Representa un tema completo seleccionable en tiempo de ejecución.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub id: Cow<'static, str>,
    pub name: Cow<'static, str>,
    pub bg_root: u32,
    pub bg_panel: u32,
    pub bg_option: u32,
    pub bg_button: u32,
    pub bg_add_sub: u32,
    pub bg_play: u32,
    pub line_separator: u32,
    pub bg_option_hover: u32,
    pub line_bar: u32,
    pub bg_selected: u32,
    pub line_menu: u32,
    pub bg_add_sub_hover: u32,
    pub bg_hover: u32,
    pub bg_play_hover: u32,
    pub text_secondary: u32,
    pub accent: u32,
    pub text_time: u32,
    pub text: u32,
    pub error: u32,
}

macro_rules! define_theme_module {
    (
        mod_name: $mod_name:ident,
        id: $id:expr,
        name: $name:expr,
        BG_ROOT: $bg_root:expr,
        BG_PANEL: $bg_panel:expr,
        BG_OPTION: $bg_option:expr,
        BG_BUTTON: $bg_button:expr,
        BG_ADD_SUB: $bg_add_sub:expr,
        BG_PLAY: $bg_play:expr,
        LINE_SEPARATOR: $line_separator:expr,
        BG_OPTION_HOVER: $bg_option_hover:expr,
        LINE_BAR: $line_bar:expr,
        BG_SELECTED: $bg_selected:expr,
        LINE_MENU: $line_menu:expr,
        BG_ADD_SUB_HOVER: $bg_add_sub_hover:expr,
        BG_HOVER: $bg_hover:expr,
        BG_PLAY_HOVER: $bg_play_hover:expr,
        TEXT_SECONDARY: $text_secondary:expr,
        ACCENT: $accent:expr,
        TEXT_TIME: $text_time:expr,
        TEXT: $text:expr $(,)?
    ) => {
        pub mod $mod_name {
            use std::borrow::Cow;

            pub const BG_ROOT: u32 = $bg_root;
            pub const BG_PANEL: u32 = $bg_panel;
            pub const BG_OPTION: u32 = $bg_option;
            pub const BG_BUTTON: u32 = $bg_button;
            pub const BG_ADD_SUB: u32 = $bg_add_sub;
            pub const BG_PLAY: u32 = $bg_play;
            pub const LINE_SEPARATOR: u32 = $line_separator;
            pub const BG_OPTION_HOVER: u32 = $bg_option_hover;
            pub const LINE_BAR: u32 = $line_bar;
            pub const BG_SELECTED: u32 = $bg_selected;
            pub const LINE_MENU: u32 = $line_menu;
            pub const BG_ADD_SUB_HOVER: u32 = $bg_add_sub_hover;
            pub const BG_HOVER: u32 = $bg_hover;
            pub const BG_PLAY_HOVER: u32 = $bg_play_hover;
            pub const TEXT_SECONDARY: u32 = $text_secondary;
            pub const ACCENT: u32 = $accent;
            pub const TEXT_TIME: u32 = $text_time;
            pub const TEXT: u32 = $text;

            pub const THEME: super::Theme = super::Theme {
                id: Cow::Borrowed($id),
                name: Cow::Borrowed($name),
                bg_root: BG_ROOT,
                bg_panel: BG_PANEL,
                bg_option: BG_OPTION,
                bg_button: BG_BUTTON,
                bg_add_sub: BG_ADD_SUB,
                bg_play: BG_PLAY,
                line_separator: LINE_SEPARATOR,
                bg_option_hover: BG_OPTION_HOVER,
                line_bar: LINE_BAR,
                bg_selected: BG_SELECTED,
                line_menu: LINE_MENU,
                bg_add_sub_hover: BG_ADD_SUB_HOVER,
                bg_hover: BG_HOVER,
                bg_play_hover: BG_PLAY_HOVER,
                text_secondary: TEXT_SECONDARY,
                accent: ACCENT,
                text_time: TEXT_TIME,
                text: TEXT,
                error: super::ERROR,
            };
        }
    };
}

define_theme_module! {
    mod_name: negro_violeta,
    id: "negro_violeta",
    name: "Negro violeta",
    BG_ROOT: 0x060609,
    BG_PANEL: 0x0F0E13,
    BG_OPTION: 0x16161B,
    BG_BUTTON: 0x1D1C22,
    BG_ADD_SUB: 0x25242B,
    BG_PLAY: 0x292830,
    LINE_SEPARATOR: 0x201F29,
    BG_OPTION_HOVER: 0x303038,
    LINE_BAR: 0x2D2C37,
    BG_SELECTED: 0x383740,
    LINE_MENU: 0x34333F,
    BG_ADD_SUB_HOVER: 0x3D3C45,
    BG_HOVER: 0x42414C,
    BG_PLAY_HOVER: 0x484753,
    TEXT_SECONDARY: 0x8A8794,
    ACCENT: 0x9C74FF,
    TEXT_TIME: 0xD6D4DC,
    TEXT: 0xFFFFFF,
}

define_theme_module! {
    mod_name: violeta_elegante,
    id: "violeta_elegante",
    name: "Violeta elegante",
    BG_ROOT: 0x08080A,
    BG_PANEL: 0x121116,
    BG_OPTION: 0x19181E,
    BG_BUTTON: 0x201F26,
    BG_ADD_SUB: 0x28272F,
    BG_PLAY: 0x2C2B35,
    LINE_SEPARATOR: 0x24212F,
    BG_OPTION_HOVER: 0x34323D,
    LINE_BAR: 0x302E3E,
    BG_SELECTED: 0x3B3947,
    LINE_MENU: 0x383547,
    BG_ADD_SUB_HOVER: 0x403E4B,
    BG_HOVER: 0x464352,
    BG_PLAY_HOVER: 0x4B4959,
    TEXT_SECONDARY: 0x8E8A9C,
    ACCENT: 0xAA80FF,
    TEXT_TIME: 0xD9D6E3,
    TEXT: 0xFFFFFF,
}

define_theme_module! {
    mod_name: violeta_profundo,
    id: "violeta_profundo",
    name: "Violeta profundo",
    BG_ROOT: 0x090613,
    BG_PANEL: 0x130D21,
    BG_OPTION: 0x1B142C,
    BG_BUTTON: 0x221A35,
    BG_ADD_SUB: 0x2A2240,
    BG_PLAY: 0x2F2547,
    LINE_SEPARATOR: 0x271A43,
    BG_OPTION_HOVER: 0x372D50,
    LINE_BAR: 0x342654,
    BG_SELECTED: 0x3E335B,
    LINE_MENU: 0x3C2C5E,
    BG_ADD_SUB_HOVER: 0x443860,
    BG_HOVER: 0x493D68,
    BG_PLAY_HOVER: 0x4F4271,
    TEXT_SECONDARY: 0x9A8DB8,
    ACCENT: 0xC084FC,
    TEXT_TIME: 0xE2D9F5,
    TEXT: 0xFFFFFF,
}

define_theme_module! {
    mod_name: violeta_premium,
    id: "violeta_premium",
    name: "Violeta premium",
    BG_ROOT: 0x07090F,
    BG_PANEL: 0x10121B,
    BG_OPTION: 0x171A24,
    BG_BUTTON: 0x1D202B,
    BG_ADD_SUB: 0x252835,
    BG_PLAY: 0x292D3B,
    LINE_SEPARATOR: 0x1F2335,
    BG_OPTION_HOVER: 0x303444,
    LINE_BAR: 0x2B3044,
    BG_SELECTED: 0x363B4D,
    LINE_MENU: 0x31374D,
    BG_ADD_SUB_HOVER: 0x3C4152,
    BG_HOVER: 0x404658,
    BG_PLAY_HOVER: 0x464C60,
    TEXT_SECONDARY: 0x9A9BB5,
    ACCENT: 0xBDA6FF,
    TEXT_TIME: 0xDDDCEE,
    TEXT: 0xF8F7FF,
}

define_theme_module! {
    mod_name: violeta_minimalista,
    id: "violeta_minimalista",
    name: "Violeta minimalista",
    BG_ROOT: 0x080809,
    BG_PANEL: 0x111113,
    BG_OPTION: 0x19191B,
    BG_BUTTON: 0x1F1F22,
    BG_ADD_SUB: 0x27282A,
    BG_PLAY: 0x2C2C2F,
    LINE_SEPARATOR: 0x232327,
    BG_OPTION_HOVER: 0x333337,
    LINE_BAR: 0x303034,
    BG_SELECTED: 0x3A3B3F,
    LINE_MENU: 0x37373C,
    BG_ADD_SUB_HOVER: 0x404044,
    BG_HOVER: 0x454549,
    BG_PLAY_HOVER: 0x4B4B50,
    TEXT_SECONDARY: 0x8C8C94,
    ACCENT: 0xA890F5,
    TEXT_TIME: 0xD4D4D8,
    TEXT: 0xFFFFFF,
}

define_theme_module! {
    mod_name: ciruela_grisacea,
    id: "ciruela_grisacea",
    name: "Ciruela grisácea",
    BG_ROOT: 0x09070A,
    BG_PANEL: 0x141017,
    BG_OPTION: 0x1C1620,
    BG_BUTTON: 0x241D28,
    BG_ADD_SUB: 0x2D2432,
    BG_PLAY: 0x322838,
    LINE_SEPARATOR: 0x29212F,
    BG_OPTION_HOVER: 0x392E41,
    LINE_BAR: 0x392E40,
    BG_SELECTED: 0x42354B,
    LINE_MENU: 0x403348,
    BG_ADD_SUB_HOVER: 0x473950,
    BG_HOVER: 0x4D3E57,
    BG_PLAY_HOVER: 0x54435F,
    TEXT_SECONDARY: 0x9586A0,
    ACCENT: 0xD9B8F0,
    TEXT_TIME: 0xDDD8E1,
    TEXT: 0xFFFFFF,
}

define_theme_module! {
    mod_name: vino_casi_negro,
    id: "vino_casi_negro",
    name: "Vino casi negro",
    BG_ROOT: 0x0D0709,
    BG_PANEL: 0x1A0E12,
    BG_OPTION: 0x231318,
    BG_BUTTON: 0x2F1920,
    BG_ADD_SUB: 0x311B22,
    BG_PLAY: 0x371D26,
    LINE_SEPARATOR: 0x391F28,
    BG_OPTION_HOVER: 0x3B2028,
    LINE_BAR: 0x3C2029,
    BG_SELECTED: 0x42242E,
    LINE_MENU: 0x44242F,
    BG_ADD_SUB_HOVER: 0x462631,
    BG_HOVER: 0x4B2934,
    BG_PLAY_HOVER: 0x522C39,
    TEXT_SECONDARY: 0xA0868F,
    ACCENT: 0xFF4D5E,
    TEXT_TIME: 0xE1D8DB,
    TEXT: 0xFFFFFF,
}

define_theme_module! {
    mod_name: violeta_negro,
    id: "violeta_negro",
    name: "Violeta negro",
    BG_ROOT: 0x0A0A0A,
    BG_PANEL: 0x141414,
    BG_OPTION: 0x1B1B1B,
    BG_BUTTON: 0x242424,
    BG_ADD_SUB: 0x262626,
    BG_PLAY: 0x2A2A2A,
    LINE_SEPARATOR: 0x2C2C2C,
    BG_OPTION_HOVER: 0x2D2D2D,
    LINE_BAR: 0x2E2E2E,
    BG_SELECTED: 0x333333,
    LINE_MENU: 0x343434,
    BG_ADD_SUB_HOVER: 0x363636,
    BG_HOVER: 0x3A3A3A,
    BG_PLAY_HOVER: 0x3F3F3F,
    TEXT_SECONDARY: 0x888888,
    ACCENT: 0x8B5CF6,
    TEXT_TIME: 0xD4D4D4,
    TEXT: 0xFFFFFF,
}

/// Lista ordenada de los 8 temas integrados.
pub const BUILTIN_THEMES: &[Theme] = &[
    negro_violeta::THEME,
    violeta_elegante::THEME,
    violeta_profundo::THEME,
    violeta_premium::THEME,
    violeta_minimalista::THEME,
    ciruela_grisacea::THEME,
    vino_casi_negro::THEME,
    violeta_negro::THEME,
];

/// Devuelve true si el id pertenece a uno de los 8 temas integrados.
pub fn is_builtin_theme_id(id: &str) -> bool {
    BUILTIN_THEMES.iter().any(|t| t.id == id)
}

/// Devuelve el tema predeterminado ("Negro violeta").
#[allow(dead_code)]
pub fn default_theme() -> Theme {
    negro_violeta::THEME.clone()
}

/// Busca un tema en una lista cualquiera por su identificador.
/// Si no existe, devuelve el tema predeterminado.
#[allow(dead_code)]
pub fn find_theme_in(themes: &[Theme], id: &str) -> Theme {
    themes
        .iter()
        .find(|t| t.id == id)
        .cloned()
        .unwrap_or_else(default_theme)
}

/// Carpeta donde se guardan los temas importados o personalizados: %APPDATA%\Kynex\themes
pub fn custom_themes_dir() -> PathBuf {
    crate::config::AppConfig::app_dir().join("themes")
}

/// Serializa y guarda un tema personalizado en %APPDATA%\Kynex\themes\<id>.json.
pub fn save_custom_theme(theme: &Theme) -> Result<(), String> {
    let id = theme.id.trim();
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("ID de tema inválido".to_string());
    }
    if is_builtin_theme_id(id) {
        return Err("No se puede sobrescribir un tema integrado".to_string());
    }

    let mut map = Map::new();
    map.insert("id".to_string(), Value::String(id.to_string()));
    map.insert(
        "name".to_string(),
        Value::String(theme.name.trim().to_string()),
    );
    map.insert(
        "BG_ROOT".to_string(),
        Value::String(format_hex(theme.bg_root)),
    );
    map.insert(
        "BG_PANEL".to_string(),
        Value::String(format_hex(theme.bg_panel)),
    );
    map.insert(
        "BG_OPTION".to_string(),
        Value::String(format_hex(theme.bg_option)),
    );
    map.insert(
        "BG_BUTTON".to_string(),
        Value::String(format_hex(theme.bg_button)),
    );
    map.insert(
        "BG_ADD_SUB".to_string(),
        Value::String(format_hex(theme.bg_add_sub)),
    );
    map.insert(
        "BG_PLAY".to_string(),
        Value::String(format_hex(theme.bg_play)),
    );
    map.insert(
        "LINE_SEPARATOR".to_string(),
        Value::String(format_hex(theme.line_separator)),
    );
    map.insert(
        "BG_OPTION_HOVER".to_string(),
        Value::String(format_hex(theme.bg_option_hover)),
    );
    map.insert(
        "LINE_BAR".to_string(),
        Value::String(format_hex(theme.line_bar)),
    );
    map.insert(
        "BG_SELECTED".to_string(),
        Value::String(format_hex(theme.bg_selected)),
    );
    map.insert(
        "LINE_MENU".to_string(),
        Value::String(format_hex(theme.line_menu)),
    );
    map.insert(
        "BG_ADD_SUB_HOVER".to_string(),
        Value::String(format_hex(theme.bg_add_sub_hover)),
    );
    map.insert(
        "BG_HOVER".to_string(),
        Value::String(format_hex(theme.bg_hover)),
    );
    map.insert(
        "BG_PLAY_HOVER".to_string(),
        Value::String(format_hex(theme.bg_play_hover)),
    );
    map.insert(
        "TEXT_SECONDARY".to_string(),
        Value::String(format_hex(theme.text_secondary)),
    );
    map.insert(
        "ACCENT".to_string(),
        Value::String(format_hex(theme.accent)),
    );
    map.insert(
        "TEXT_TIME".to_string(),
        Value::String(format_hex(theme.text_time)),
    );
    map.insert("TEXT".to_string(), Value::String(format_hex(theme.text)));
    map.insert("ERROR".to_string(), Value::String(format_hex(theme.error)));

    let dir = custom_themes_dir();
    fs::create_dir_all(&dir)
        .map_err(|_| "No se pudo crear la carpeta %APPDATA%\\Kynex\\themes".to_string())?;
    let json = serde_json::to_string_pretty(&Value::Object(map))
        .map_err(|_| "No se pudo serializar el tema".to_string())?;
    fs::write(dir.join(format!("{id}.json")), json)
        .map_err(|_| "No se pudo guardar el tema en %APPDATA%".to_string())
}

/// Elimina un tema personalizado en %APPDATA%\Kynex\themes\<id>.json.
/// Protege los 8 temas integrados.
pub fn delete_custom_theme(theme_id: &str) -> Result<(), String> {
    let id = theme_id.trim();
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("ID de tema inválido".to_string());
    }
    if is_builtin_theme_id(id) {
        return Err("No se puede eliminar un tema integrado".to_string());
    }
    let path = custom_themes_dir().join(format!("{id}.json"));
    if !path.exists() {
        return Err("El tema personalizado no existe en disco".to_string());
    }
    fs::remove_file(&path).map_err(|_| "No se pudo eliminar el archivo del tema".to_string())
}

/// Valida un color HEX estricto con formato `#RRGGBB`.
fn parse_hex_field(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u32, String> {
    let val = obj
        .get(key)
        .ok_or_else(|| format!("No se pudo importar el tema: falta el campo {key}"))?;
    let s = val
        .as_str()
        .ok_or_else(|| format!("No se pudo importar el tema: HEX inválido en el campo {key}"))?
        .trim();

    if s.len() != 7 || !s.starts_with('#') || !s[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "No se pudo importar el tema: HEX inválido en el campo {key}"
        ));
    }

    u32::from_str_radix(&s[1..], 16)
        .map_err(|_| format!("No se pudo importar el tema: HEX inválido en el campo {key}"))
}

/// Parsea y valida estrictamente un JSON de tema.
pub fn parse_theme_json(content: &str) -> Result<Theme, String> {
    let root: Value = serde_json::from_str(content)
        .map_err(|_| "No se pudo importar el tema: el archivo no es un JSON válido".to_string())?;
    let obj = root
        .as_object()
        .ok_or_else(|| "No se pudo importar el tema: el JSON debe ser un objeto".to_string())?;

    let id = obj
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "No se pudo importar el tema: falta el campo id".to_string())?;

    if !id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(
            "No se pudo importar el tema: el campo id solo admite letras, números, '_' y '-'"
                .to_string(),
        );
    }

    if is_builtin_theme_id(id) {
        return Err(format!(
            "No se pudo importar el tema: el identificador '{id}' ya pertenece a un tema integrado"
        ));
    }

    let name = obj
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "No se pudo importar el tema: falta el campo name".to_string())?;

    let error = if obj.contains_key("ERROR") {
        parse_hex_field(obj, "ERROR")?
    } else {
        ERROR
    };

    Ok(Theme {
        id: Cow::Owned(id.to_string()),
        name: Cow::Owned(name.to_string()),
        bg_root: parse_hex_field(obj, "BG_ROOT")?,
        bg_panel: parse_hex_field(obj, "BG_PANEL")?,
        bg_option: parse_hex_field(obj, "BG_OPTION")?,
        bg_button: parse_hex_field(obj, "BG_BUTTON")?,
        bg_add_sub: parse_hex_field(obj, "BG_ADD_SUB")?,
        bg_play: parse_hex_field(obj, "BG_PLAY")?,
        line_separator: parse_hex_field(obj, "LINE_SEPARATOR")?,
        bg_option_hover: parse_hex_field(obj, "BG_OPTION_HOVER")?,
        line_bar: parse_hex_field(obj, "LINE_BAR")?,
        bg_selected: parse_hex_field(obj, "BG_SELECTED")?,
        line_menu: parse_hex_field(obj, "LINE_MENU")?,
        bg_add_sub_hover: parse_hex_field(obj, "BG_ADD_SUB_HOVER")?,
        bg_hover: parse_hex_field(obj, "BG_HOVER")?,
        bg_play_hover: parse_hex_field(obj, "BG_PLAY_HOVER")?,
        text_secondary: parse_hex_field(obj, "TEXT_SECONDARY")?,
        accent: parse_hex_field(obj, "ACCENT")?,
        text_time: parse_hex_field(obj, "TEXT_TIME")?,
        text: parse_hex_field(obj, "TEXT")?,
        error,
    })
}

/// Importa un archivo JSON de tema, lo valida y lo copia a %APPDATA%\Kynex\themes\.
pub fn import_theme_file(path: &Path) -> Result<Theme, String> {
    let content = fs::read_to_string(path)
        .map_err(|_| "No se pudo importar el tema: no se pudo leer el archivo".to_string())?;
    let theme = parse_theme_json(&content)?;

    let dir = custom_themes_dir();
    fs::create_dir_all(&dir).map_err(|_| {
        "No se pudo importar el tema: no se pudo crear la carpeta themes".to_string()
    })?;

    let dest = dir.join(format!("{}.json", theme.id));
    fs::write(&dest, content)
        .map_err(|_| "No se pudo importar el tema: no se pudo guardar en %APPDATA%".to_string())?;

    Ok(theme)
}

/// Carga los 8 temas integrados + los temas válidos en %APPDATA%\Kynex\themes\.
/// Devuelve también la lista de archivos inválidos ignorados con su motivo.
pub fn load_all_themes_with_warnings() -> (Vec<Theme>, Vec<String>) {
    let mut themes: Vec<Theme> = BUILTIN_THEMES.to_vec();
    let mut warnings: Vec<String> = Vec::new();
    let dir = custom_themes_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return (themes, warnings);
    };

    let mut custom: Vec<Theme> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("json") {
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("tema.json")
                .to_string();
            match fs::read_to_string(&path) {
                Ok(content) => match parse_theme_json(&content) {
                    Ok(theme) => {
                        if !custom.iter().any(|t| t.id == theme.id) {
                            custom.push(theme);
                        }
                    }
                    Err(reason) => {
                        let short = reason
                            .strip_prefix("No se pudo importar el tema: ")
                            .unwrap_or(&reason);
                        warnings.push(format!("{file_name}: {short}"));
                    }
                },
                Err(_) => {
                    warnings.push(format!("{file_name}: no se pudo leer el archivo"));
                }
            }
        }
    }
    custom.sort_by(|a, b| a.name.cmp(&b.name));
    themes.extend(custom);
    (themes, warnings)
}
