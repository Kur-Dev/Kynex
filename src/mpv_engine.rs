use crate::config::{AppConfig, DecodeMode, SubtitleStyleConfig};
use libloading::{Library, Symbol};
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::sync::Arc;

#[repr(C)]
struct MpvHandle {
    _private: [u8; 0],
}

const MPV_FORMAT_STRING: c_int = 1;
const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_DOUBLE: c_int = 5;

type FnMpvCreate = unsafe extern "C" fn() -> *mut MpvHandle;
type FnMpvInitialize = unsafe extern "C" fn(*mut MpvHandle) -> c_int;
type FnMpvTerminateDestroy = unsafe extern "C" fn(*mut MpvHandle);
type FnMpvSetOption =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, c_int, *mut c_void) -> c_int;
type FnMpvSetOptionString =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type FnMpvCommand = unsafe extern "C" fn(*mut MpvHandle, *const *const c_char) -> c_int;
type FnMpvCommandString = unsafe extern "C" fn(*mut MpvHandle, *const c_char) -> c_int;
type FnMpvGetProperty =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, c_int, *mut c_void) -> c_int;
type FnMpvSetPropertyString =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type FnMpvFree = unsafe extern "C" fn(*mut c_void);
type FnMpvErrorString = unsafe extern "C" fn(c_int) -> *const c_char;

struct MpvApi {
    _lib: Arc<Library>,
    create: FnMpvCreate,
    initialize: FnMpvInitialize,
    terminate_destroy: FnMpvTerminateDestroy,
    set_option: FnMpvSetOption,
    set_option_string: FnMpvSetOptionString,
    command: FnMpvCommand,
    command_string: FnMpvCommandString,
    get_property: FnMpvGetProperty,
    set_property_string: FnMpvSetPropertyString,
    free: FnMpvFree,
    error_string: FnMpvErrorString,
}

impl MpvApi {
    fn load() -> Result<Self, String> {
        unsafe {
            let lib = Library::new("libmpv-2.dll")
                .map_err(|e| format!("No se encontro libmpv-2.dll: {e}"))?;
            let lib = Arc::new(lib);

            let create: Symbol<FnMpvCreate> =
                lib.get(b"mpv_create\0").map_err(|e| e.to_string())?;
            let initialize: Symbol<FnMpvInitialize> =
                lib.get(b"mpv_initialize\0").map_err(|e| e.to_string())?;
            let terminate_destroy: Symbol<FnMpvTerminateDestroy> = lib
                .get(b"mpv_terminate_destroy\0")
                .map_err(|e| e.to_string())?;
            let set_option: Symbol<FnMpvSetOption> =
                lib.get(b"mpv_set_option\0").map_err(|e| e.to_string())?;
            let set_option_string: Symbol<FnMpvSetOptionString> = lib
                .get(b"mpv_set_option_string\0")
                .map_err(|e| e.to_string())?;
            let command: Symbol<FnMpvCommand> =
                lib.get(b"mpv_command\0").map_err(|e| e.to_string())?;
            let command_string: Symbol<FnMpvCommandString> = lib
                .get(b"mpv_command_string\0")
                .map_err(|e| e.to_string())?;
            let get_property: Symbol<FnMpvGetProperty> =
                lib.get(b"mpv_get_property\0").map_err(|e| e.to_string())?;
            let set_property_string: Symbol<FnMpvSetPropertyString> = lib
                .get(b"mpv_set_property_string\0")
                .map_err(|e| e.to_string())?;
            let free: Symbol<FnMpvFree> = lib.get(b"mpv_free\0").map_err(|e| e.to_string())?;
            let error_string: Symbol<FnMpvErrorString> =
                lib.get(b"mpv_error_string\0").map_err(|e| e.to_string())?;

            Ok(Self {
                create: *create,
                initialize: *initialize,
                terminate_destroy: *terminate_destroy,
                set_option: *set_option,
                set_option_string: *set_option_string,
                command: *command,
                command_string: *command_string,
                get_property: *get_property,
                set_property_string: *set_property_string,
                free: *free,
                error_string: *error_string,
                _lib: lib,
            })
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct PlaybackState {
    pub time_pos: f64,
    pub duration: f64,
    pub volume: f64,
    pub paused: bool,
    pub muted: bool,
    pub idle_active: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct TrackInfo {
    pub id: i64,
    pub track_type: String,
    pub title: String,
    pub lang: String,
    pub codec: String,
    pub external: bool,
    pub selected: bool,
}

impl TrackInfo {
    pub fn is_bitmap_subtitle(&self) -> bool {
        matches!(
            self.codec.to_ascii_lowercase().as_str(),
            "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub"
        )
    }

    pub fn display_label(&self, index: usize) -> String {
        let mut parts = Vec::new();
        if !self.title.is_empty() {
            parts.push(self.title.clone());
        }
        if !self.lang.is_empty() {
            parts.push(format!("[{}]", self.lang));
        }
        if self.external {
            parts.push("(Externo)".to_string());
        }
        if parts.is_empty() {
            format!("Pista {index}")
        } else {
            parts.join(" ")
        }
    }
}

pub struct MpvEngine {
    api: MpvApi,
    handle: *mut MpvHandle,
}

unsafe impl Send for MpvEngine {}
unsafe impl Sync for MpvEngine {}

impl MpvEngine {
    pub fn show_osd_text(&self, text: &str) {
        let escaped = text.replace('"', "\\\"");
        self.command_str(&format!("show-text \"{escaped}\" 1500"));
    }

    pub fn new(wid: isize) -> Result<Self, String> {
        let api = MpvApi::load()?;

        unsafe {
            let handle = (api.create)();
            if handle.is_null() {
                return Err("mpv_create devolvio null".into());
            }

            let engine = Self { api, handle };

            let wid_name = CString::new("wid").unwrap();
            let mut wid_val: i64 = wid as i64;
            (engine.api.set_option)(
                engine.handle,
                wid_name.as_ptr(),
                MPV_FORMAT_INT64,
                &mut wid_val as *mut i64 as *mut c_void,
            );

            engine.set_option_str("terminal", "yes");
            engine.set_option_str("msg-level", "all=warn,ytdl_hook=debug,cplayer=info,vo=info");
            engine.set_option_str("vo", "gpu");
            engine.set_option_str("hwdec", "auto-safe");
            engine.set_option_str("hwdec-codecs", DecodeMode::AutoSafe.mpv_hwdec_codecs());
            engine.set_option_str("profile", "fast");
            engine.set_option_str("scale", "bilinear");
            engine.set_option_str("keep-open", "yes");
            engine.set_option_str("osc", "no");
            engine.set_option_str("osd-level", "1");
            engine.set_option_str("osd-bar", "no");
            engine.set_option_str("osd-align-x", "right");
            engine.set_option_str("osd-align-y", "top");
            engine.set_option_str("osd-font-size", "32");
            engine.set_option_str("osd-duration", "1500");
            engine.set_option_str("volume-max", "200");
            engine.set_option_str("input-default-bindings", "no");
            engine.set_option_str("input-vo-keyboard", "no");

            // Buffer amplio y reconexión HTTP para reducir "Almacenando..." en videos largos
            engine.set_option_str("cache", "yes");
            engine.set_option_str("demuxer-max-bytes", "256MiB");
            engine.set_option_str("demuxer-max-back-bytes", "64MiB");
            engine.set_option_str("demuxer-readahead-secs", "120");
            engine.set_option_str("network-timeout", "15");
            engine.set_option_str(
                "stream-lavf-o",
                "reconnect=1,reconnect_streamed=1,reconnect_delay_max=5",
            );

            // Prioridad de idioma y detección robusta de subtítulos
            engine.set_option_str("slang", "spa,es,es-419,es-ES,lat,eng,en");
            engine.set_option_str("sub-auto", "fuzzy");
            engine.set_option_str("sub-codepage", "utf8:cp1252");
            engine.set_option_str("demuxer-mkv-subtitle-preroll", "yes");

            // DirectWrite + carpeta de fuentes de Nymex (%APPDATA%\Nymex\fonts)
            engine.set_option_str("sub-font-provider", "directwrite");
            let app_fonts = AppConfig::app_dir().join("fonts");
            if app_fonts.is_dir() {
                engine.set_option_str("sub-fonts-dir", &app_fonts.to_string_lossy());
            } else if let Ok(exe_path) = std::env::current_exe() {
                if let Some(dir) = exe_path.parent() {
                    let local_fonts = dir.join("fonts");
                    if local_fonts.is_dir() {
                        engine.set_option_str("sub-fonts-dir", &local_fonts.to_string_lossy());
                    }
                }
            }

            // Anclaje inferior estable para subtítulos
            engine.set_option_str("sub-align-y", "bottom");
            engine.set_option_str("sub-pos", "100");
            engine.set_option_str("sub-use-margins", "yes");
            engine.set_option_str("sub-scale-by-window", "yes");
            engine.set_option_str("sub-ass-override", "force");

            let err = (engine.api.initialize)(engine.handle);
            if err < 0 {
                let msg = CStr::from_ptr((engine.api.error_string)(err))
                    .to_string_lossy()
                    .into_owned();
                return Err(format!("mpv_initialize fallo: {msg}"));
            }

            Ok(engine)
        }
    }

    pub fn set_option_str(&self, name: &str, value: &str) {
        if let (Ok(n), Ok(v)) = (CString::new(name), CString::new(value)) {
            unsafe {
                (self.api.set_option_string)(self.handle, n.as_ptr(), v.as_ptr());
            }
        }
    }

    pub fn set_property_str(&self, name: &str, value: &str) {
        if let (Ok(n), Ok(v)) = (CString::new(name), CString::new(value)) {
            unsafe {
                (self.api.set_property_string)(self.handle, n.as_ptr(), v.as_ptr());
            }
        }
    }

    pub fn apply_decode_mode(&self, mode: DecodeMode) {
        self.set_property_str("hwdec", mode.mpv_hwdec());
        self.set_property_str("hwdec-codecs", mode.mpv_hwdec_codecs());
    }

    pub fn set_ytdl_format(&self, fmt: &str) {
        self.set_property_str("ytdl-format", fmt);
    }

    pub fn seek_absolute(&self, pos: f64) {
        self.command_str(&format!("seek {:.3} absolute+exact", pos.max(0.0)));
    }

    /// Calcula y aplica `sub-margin-y` para mantener los subtítulos encima de la barra
    /// cuando está visible y por encima del borde negro inferior del vídeo cuando se oculta.
    pub fn sync_subtitle_position(
        &self,
        has_media: bool,
        show_bar: bool,
        controls_height: f32,
        win_height: f32,
        scale_factor: f32,
        last_sub_margin: &mut i32,
    ) {
        let scale = scale_factor.max(1.0);
        let osd_h = self.get_i64("osd-dimensions/h") as f32;
        let effective_h = if osd_h > 100.0 {
            osd_h
        } else {
            (win_height * scale).max(240.0)
        };
        let bottom_black_bar = (self.get_i64("osd-dimensions/mb") as f32).max(0.0);

        let desired_margin = if has_media && show_bar {
            let bar_phys = (controls_height + 16.0) * scale;
            let min_phys = 24.0 * scale;
            let needed_phys = (bar_phys - bottom_black_bar).max(min_phys);
            ((needed_phys * 720.0) / effective_h)
                .round()
                .clamp(24.0, 320.0) as i32
        } else {
            24
        };

        if desired_margin != *last_sub_margin {
            *last_sub_margin = desired_margin;
            self.set_property_str("sub-margin-y", &desired_margin.to_string());
        }
    }

    pub fn apply_subtitle_style(&self, style: &SubtitleStyleConfig) {
        let text_alpha = match style.text_opacity {
            85 => "D9",
            70 => "B3",
            _ => "FF",
        };
        let back_alpha = match style.back_opacity {
            45 => "73",
            75 => "BF",
            90 => "E6",
            _ => "00",
        };

        self.set_property_str("sub-ass-override", "force");
        self.set_property_str("sub-font", &style.font_family);
        self.set_property_str(
            "sub-ass-style-overrides",
            &format!(
                "FontName={},Underline={}",
                style.font_family,
                if style.underline { 1 } else { 0 }
            ),
        );
        self.set_property_str("sub-scale", "1.0");
        self.set_property_str("sub-font-size", &format!("{:.0}", style.font_size));
        self.set_property_str("sub-bold", if style.bold { "yes" } else { "no" });
        self.set_property_str("sub-italic", if style.italic { "yes" } else { "no" });
        self.set_property_str("sub-color", &format!("#{}FFFFFF", text_alpha));
        self.set_property_str("sub-border-size", &format!("{:.1}", style.border_size));
        self.set_property_str("sub-border-color", "#E6000000");
        self.set_property_str("sub-shadow-offset", &format!("{:.1}", style.shadow_offset));
        self.set_property_str("sub-shadow-color", "#E6000000");
        self.set_property_str("sub-back-color", &format!("#{}000000", back_alpha));
        self.set_property_str("sub-margin-x", &style.margin_x.to_string());
        self.set_property_str("sub-align-y", "bottom");
        self.set_property_str("sub-pos", "100");
    }

    pub fn reset_subtitle_auto(&self) {
        self.set_property_str("sid", "auto");
    }

    pub fn load_file(&self, path: &str) {
        if let (Ok(cmd), Ok(file)) = (CString::new("loadfile"), CString::new(path)) {
            let args = [cmd.as_ptr(), file.as_ptr(), std::ptr::null()];
            unsafe {
                (self.api.command)(self.handle, args.as_ptr());
            }
        }
    }

    pub fn add_subtitle(&self, path: &str) {
        if let (Ok(cmd), Ok(file), Ok(flag)) = (
            CString::new("sub-add"),
            CString::new(path),
            CString::new("select"),
        ) {
            let args = [cmd.as_ptr(), file.as_ptr(), flag.as_ptr(), std::ptr::null()];
            unsafe {
                (self.api.command)(self.handle, args.as_ptr());
            }
        }
    }

    pub fn set_subtitle_track(&self, id: Option<i64>) {
        match id {
            Some(tid) => self.set_property_str("sid", &tid.to_string()),
            None => self.set_property_str("sid", "no"),
        }
    }

    pub fn set_audio_track(&self, id: Option<i64>) {
        match id {
            Some(tid) => self.set_property_str("aid", &tid.to_string()),
            None => self.set_property_str("aid", "no"),
        }
    }

    pub fn set_video_track(&self, id: i64) {
        self.set_property_str("vid", &id.to_string());
    }

    pub fn command_str(&self, cmd: &str) {
        if let Ok(c) = CString::new(cmd) {
            unsafe {
                (self.api.command_string)(self.handle, c.as_ptr());
            }
        }
    }

    pub fn toggle_pause(&self) {
        self.command_str("cycle pause");
    }

    pub fn get_bool_prop(&self, prop: &str) -> bool {
        self.get_bool(prop)
    }

    pub fn get_string_prop(&self, prop: &str) -> String {
        self.get_string(prop)
    }

    pub fn get_media_title(&self) -> String {
        self.get_string("media-title")
    }

    pub fn get_path(&self) -> String {
        self.get_string("path")
    }

    pub fn get_chapter_count(&self) -> i64 {
        self.get_i64("chapter-list/count")
    }

    pub fn get_current_chapter(&self) -> i64 {
        let val = self.get_i64("chapter");
        if val < 0 { -1 } else { val }
    }

    pub fn get_chapter_info(&self, idx: i64) -> (String, f64) {
        let title = self.get_string(&format!("chapter-list/{idx}/title"));
        let time = self.get_f64(&format!("chapter-list/{idx}/time"));
        (title, time)
    }

    pub fn get_video_tracks(&self) -> Vec<(i64, i64)> {
        let count = self.get_i64("track-list/count");
        let mut out = Vec::new();
        for i in 0..count {
            if self.get_string(&format!("track-list/{i}/type")) == "video" {
                let id = self.get_i64(&format!("track-list/{i}/id"));
                let h = self.get_i64(&format!("track-list/{i}/demux-h"));
                if id > 0 && h > 0 {
                    out.push((id, h));
                }
            }
        }
        out
    }

    fn get_f64(&self, prop: &str) -> f64 {
        let Ok(name) = CString::new(prop) else {
            return 0.0;
        };
        let mut val: c_double = 0.0;
        let res = unsafe {
            (self.api.get_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_DOUBLE,
                &mut val as *mut c_double as *mut c_void,
            )
        };
        if res == 0 { val } else { 0.0 }
    }

    fn get_i64(&self, prop: &str) -> i64 {
        let Ok(name) = CString::new(prop) else {
            return 0;
        };
        let mut val: i64 = 0;
        let res = unsafe {
            (self.api.get_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_INT64,
                &mut val as *mut i64 as *mut c_void,
            )
        };
        if res == 0 { val } else { 0 }
    }

    fn get_bool(&self, prop: &str) -> bool {
        let Ok(name) = CString::new(prop) else {
            return false;
        };
        let mut val: c_int = 0;
        let res = unsafe {
            (self.api.get_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_FLAG,
                &mut val as *mut c_int as *mut c_void,
            )
        };
        res == 0 && val != 0
    }

    fn get_string(&self, prop: &str) -> String {
        let Ok(name) = CString::new(prop) else {
            return String::new();
        };
        let mut ptr: *mut c_char = std::ptr::null_mut();
        let res = unsafe {
            (self.api.get_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_STRING,
                &mut ptr as *mut *mut c_char as *mut c_void,
            )
        };
        if res == 0 && !ptr.is_null() {
            unsafe {
                let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
                (self.api.free)(ptr as *mut c_void);
                s
            }
        } else {
            String::new()
        }
    }

    pub fn get_tracks(&self) -> Vec<TrackInfo> {
        let count = self.get_i64("track-list/count");
        let mut list = Vec::with_capacity(count.max(0) as usize);
        for i in 0..count {
            let track_type = self.get_string(&format!("track-list/{i}/type"));
            if track_type == "audio" || track_type == "sub" {
                list.push(TrackInfo {
                    id: self.get_i64(&format!("track-list/{i}/id")),
                    track_type,
                    title: self.get_string(&format!("track-list/{i}/title")),
                    lang: self.get_string(&format!("track-list/{i}/lang")),
                    codec: self.get_string(&format!("track-list/{i}/codec")),
                    external: self.get_bool(&format!("track-list/{i}/external")),
                    selected: self.get_bool(&format!("track-list/{i}/selected")),
                });
            }
        }
        list
    }

    pub fn get_state(&self) -> PlaybackState {
        PlaybackState {
            time_pos: self.get_f64("time-pos"),
            duration: self.get_f64("duration"),
            volume: self.get_f64("volume"),
            paused: self.get_bool("pause"),
            muted: self.get_bool("mute"),
            idle_active: self.get_bool("idle-active"),
        }
    }

    pub fn stop(&self) {
        self.command_str("stop");
    }

    pub fn get_stream_metrics(&self) -> crate::streaming::StreamMetrics {
        let vid = self.get_string("vid");
        let aid = self.get_string("aid");
        let has_video_track = !vid.is_empty() && vid != "no";
        let has_audio_track = !aid.is_empty() && aid != "no";
        let vo_configured =
            self.get_bool("vo-configured") || self.get_i64("video-out-params/w") > 0;
        crate::streaming::StreamMetrics {
            paused_for_cache: self.get_bool("paused-for-cache"),
            demuxer_cache_duration: self.get_f64("demuxer-cache-duration"),
            idle_active: self.get_bool("idle-active"),
            has_video_or_audio: has_video_track || has_audio_track,
            vo_configured,
            has_video_track,
            has_audio_track,
        }
    }
}

impl Drop for MpvEngine {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                (self.api.terminate_destroy)(self.handle);
            }
        }
    }
}
