use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserCandidate {
    pub name: &'static str,
    pub ytdl_spec: String,
}

fn temp_cookies_root() -> PathBuf {
    env::temp_dir().join("kynex_browser_cookies")
}

fn detect_windows_default_browser() -> Option<&'static str> {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("reg.exe");
        cmd.args([
            "query",
            r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
            "/v",
            "ProgId",
        ]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                let txt = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
                if txt.contains("chrome") {
                    return Some("chrome");
                }
                if txt.contains("msedge") || txt.contains("edge") {
                    return Some("edge");
                }
                if txt.contains("firefox") {
                    return Some("firefox");
                }
                if txt.contains("brave") {
                    return Some("brave");
                }
                if txt.contains("opera") {
                    return Some("opera");
                }
                if txt.contains("vivaldi") {
                    return Some("vivaldi");
                }
            }
        }
    }
    None
}

fn try_stage_chromium_profile(
    browser_name: &'static str,
    user_data_dir: &Path,
    cookie_rel_paths: &[&str],
) -> Option<BrowserCandidate> {
    if !user_data_dir.is_dir() {
        return None;
    }

    let mut found_cookie_rel: Option<&str> = None;
    for rel in cookie_rel_paths {
        let candidate = user_data_dir.join(rel);
        if candidate.is_file() {
            found_cookie_rel = Some(*rel);
            break;
        }
    }

    let cookie_rel = found_cookie_rel?;
    let src_cookie = user_data_dir.join(cookie_rel);

    let staged_root = temp_cookies_root().join(browser_name);
    let dst_cookie = staged_root.join(cookie_rel);
    if let Some(parent) = dst_cookie.parent() {
        let _ = fs::create_dir_all(parent);
    }

    if fs::copy(&src_cookie, &dst_cookie).is_ok() {
        let src_local_state = user_data_dir.join("Local State");
        if src_local_state.is_file() {
            let _ = fs::copy(&src_local_state, staged_root.join("Local State"));
        }
        return Some(BrowserCandidate {
            name: browser_name,
            ytdl_spec: format!("{browser_name}:{}", staged_root.display()),
        });
    }

    if dst_cookie.is_file() {
        return Some(BrowserCandidate {
            name: browser_name,
            ytdl_spec: format!("{browser_name}:{}", staged_root.display()),
        });
    }

    Some(BrowserCandidate {
        name: browser_name,
        ytdl_spec: browser_name.to_string(),
    })
}

fn has_firefox_cookies(profiles_dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(profiles_dir) else {
        return false;
    };
    entries
        .flatten()
        .any(|entry| entry.path().is_dir() && entry.path().join("cookies.sqlite").is_file())
}

/// Detecta los navegadores disponibles en Windows, priorizando el navegador predeterminado del sistema.
pub fn detect_browser_candidates() -> Vec<BrowserCandidate> {
    let mut candidates = Vec::new();

    let appdata = env::var_os("APPDATA").map(PathBuf::from);
    let local_appdata = env::var_os("LOCALAPPDATA").map(PathBuf::from);

    if let Some(ref roaming) = appdata {
        let ff_profiles = roaming.join("Mozilla").join("Firefox").join("Profiles");
        if has_firefox_cookies(&ff_profiles) {
            candidates.push(BrowserCandidate {
                name: "firefox",
                ytdl_spec: "firefox".to_string(),
            });
        }
    }

    if let Some(ref local) = local_appdata {
        let chromium_specs: [(&str, PathBuf, &[&str]); 5] = [
            (
                "edge",
                local.join("Microsoft").join("Edge").join("User Data"),
                &["Default\\Network\\Cookies", "Default\\Cookies"],
            ),
            (
                "chrome",
                local.join("Google").join("Chrome").join("User Data"),
                &["Default\\Network\\Cookies", "Default\\Cookies"],
            ),
            (
                "brave",
                local
                    .join("BraveSoftware")
                    .join("Brave-Browser")
                    .join("User Data"),
                &["Default\\Network\\Cookies", "Default\\Cookies"],
            ),
            (
                "vivaldi",
                local.join("Vivaldi").join("User Data"),
                &["Default\\Network\\Cookies", "Default\\Cookies"],
            ),
            (
                "chromium",
                local.join("Chromium").join("User Data"),
                &["Default\\Network\\Cookies", "Default\\Cookies"],
            ),
        ];

        for (name, dir, rels) in chromium_specs {
            if let Some(c) = try_stage_chromium_profile(name, &dir, rels) {
                candidates.push(c);
            }
        }
    }

    if let Some(ref roaming) = appdata {
        let opera_dir = roaming.join("Opera Software").join("Opera Stable");
        if let Some(c) =
            try_stage_chromium_profile("opera", &opera_dir, &["Network\\Cookies", "Cookies"])
        {
            candidates.push(c);
        }
    }

    let default_browser = detect_windows_default_browser();

    candidates.sort_by_key(|c| {
        if Some(c.name) == default_browser {
            0
        } else {
            1
        }
    });

    candidates
}

pub fn format_ytdl_raw_options(candidate: &BrowserCandidate) -> String {
    format!("cookies-from-browser={}", candidate.ytdl_spec)
}
