use crate::config::AppConfig;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const SUBTITLE_FONTS: [&str; 5] = ["Arial", "Open Sans", "Noto Sans", "PT Serif", "Bebas Neue"];

#[derive(Clone, Debug, Default)]
pub struct FontInstallStatus {
    pub installing: bool,
    pub current_font: Option<String>,
}

pub type FontInstallHandle = Arc<Mutex<FontInstallStatus>>;

fn is_font_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| matches!(ext.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc"))
        .unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn register_font_file_windows(path: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::Gdi::AddFontResourceExW;
    const FR_PRIVATE: u32 = 0x10;
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    unsafe {
        AddFontResourceExW(wide.as_ptr(), FR_PRIVATE, std::ptr::null());
    }
}

#[cfg(not(target_os = "windows"))]
fn register_font_file_windows(_path: &Path) {}

fn copy_and_register_fonts_from_dir(src_dir: &Path, dst_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(src_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() && is_font_file(&p) {
            if let Some(fname) = p.file_name() {
                let target = dst_dir.join(fname);
                if !target.exists() {
                    let _ = std::fs::copy(&p, &target);
                }
                if target.exists() {
                    register_font_file_windows(&target);
                } else {
                    register_font_file_windows(&p);
                }
            }
        }
    }
}

fn system_font_exists(file_hints: &[&str]) -> bool {
    let mut dirs: Vec<PathBuf> = vec![PathBuf::from(r"C:\Windows\Fonts")];
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(
            PathBuf::from(local)
                .join("Microsoft")
                .join("Windows")
                .join("Fonts"),
        );
    }
    for dir in dirs {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if file_hints.iter().any(|h| name.contains(h)) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(target_os = "windows")]
fn download_silent(url: &str, dest: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let status = std::process::Command::new("curl.exe")
        .args(["-sL", "--fail", "--max-time", "12", "-o"])
        .arg(dest)
        .arg(url)
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    matches!(status, Ok(s) if s.success())
        && dest.exists()
        && std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0) > 1024
}

#[cfg(not(target_os = "windows"))]
fn download_silent(_url: &str, _dest: &Path) -> bool {
    false
}

pub fn prepare_and_register_fonts() -> FontInstallHandle {
    let status = Arc::new(Mutex::new(FontInstallStatus::default()));
    let app_fonts = AppConfig::app_dir().join("fonts");
    let _ = std::fs::create_dir_all(&app_fonts);

    let mut source_dirs: Vec<PathBuf> = vec![PathBuf::from("fonts")];
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(dir) = exe_path.parent() {
            source_dirs.push(dir.join("fonts"));
        }
    }

    for dir in source_dirs {
        if dir.is_dir() {
            copy_and_register_fonts_from_dir(&dir, &app_fonts);
        }
    }

    if let Ok(entries) = std::fs::read_dir(&app_fonts) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() && is_font_file(&p) {
                register_font_file_windows(&p);
            }
        }
    }

    let fonts_to_ensure: Vec<(&str, &str, &str, &[&str])> = vec![
        (
            "Open Sans",
            "OpenSans-Regular.ttf",
            "https://github.com/google/fonts/raw/main/ofl/opensans/OpenSans%5Bwdth%2Cwght%5D.ttf",
            &["opensans"],
        ),
        (
            "Noto Sans",
            "NotoSans-Regular.ttf",
            "https://github.com/google/fonts/raw/main/ofl/notosans/NotoSans%5Bwdth%2Cwght%5D.ttf",
            &["notosans"],
        ),
        (
            "PT Serif",
            "PT_Serif-Web-Regular.ttf",
            "https://github.com/google/fonts/raw/main/ofl/ptserif/PT_Serif-Web-Regular.ttf",
            &["pt_serif", "ptserif"],
        ),
        (
            "Bebas Neue",
            "BebasNeue-Regular.ttf",
            "https://github.com/google/fonts/raw/main/ofl/bebasneue/BebasNeue-Regular.ttf",
            &["bebasneue"],
        ),
    ];

    let missing: Vec<(&str, &str, &str)> = fonts_to_ensure
        .into_iter()
        .filter(|(_, fname, _, hints)| {
            !app_fonts.join(fname).exists() && !system_font_exists(hints)
        })
        .map(|(display, fname, url, _)| (display, fname, url))
        .collect();

    if !missing.is_empty() {
        if let Ok(mut guard) = status.lock() {
            guard.installing = true;
            guard.current_font = Some(missing[0].0.to_string());
        }

        let worker_status = Arc::clone(&status);
        std::thread::spawn(move || {
            for (display, file_name, url) in missing {
                if let Ok(mut guard) = worker_status.lock() {
                    guard.current_font = Some(display.to_string());
                }
                let dest = app_fonts.join(file_name);
                if download_silent(url, &dest) {
                    register_font_file_windows(&dest);
                } else {
                    let _ = std::fs::remove_file(&dest);
                }
            }
            if let Ok(mut guard) = worker_status.lock() {
                guard.installing = false;
                guard.current_font = None;
            }
        });
    }

    status
}

pub fn read_status(handle: &FontInstallHandle) -> FontInstallStatus {
    handle.lock().map(|g| g.clone()).unwrap_or_default()
}
