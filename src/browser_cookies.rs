use crate::config::CookieBrowser;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static LAST_WORKING_BROWSER: OnceLock<Mutex<Option<&'static str>>> = OnceLock::new();
static DPAPI_FAILED_BROWSERS: OnceLock<Mutex<Vec<&'static str>>> = OnceLock::new();
static V20_ABE_BROWSERS: OnceLock<Mutex<Vec<&'static str>>> = OnceLock::new();
static CACHED_CANDIDATES: OnceLock<Mutex<Option<Vec<BrowserCandidate>>>> = OnceLock::new();

fn last_working_lock() -> &'static Mutex<Option<&'static str>> {
    LAST_WORKING_BROWSER.get_or_init(|| Mutex::new(None))
}

fn dpapi_failed_lock() -> &'static Mutex<Vec<&'static str>> {
    DPAPI_FAILED_BROWSERS.get_or_init(|| Mutex::new(Vec::new()))
}

fn v20_abe_lock() -> &'static Mutex<Vec<&'static str>> {
    V20_ABE_BROWSERS.get_or_init(|| Mutex::new(Vec::new()))
}

fn cached_candidates_lock() -> &'static Mutex<Option<Vec<BrowserCandidate>>> {
    CACHED_CANDIDATES.get_or_init(|| Mutex::new(None))
}

pub fn mark_working_browser(name: &'static str) {
    if let Ok(mut guard) = last_working_lock().lock() {
        *guard = Some(name);
    }
    if let Ok(mut failed) = dpapi_failed_lock().lock() {
        failed.retain(|&b| b != name);
    }
}

pub fn mark_browser_dpapi_failed(name: &'static str) {
    if let Ok(mut failed) = dpapi_failed_lock().lock() {
        if !failed.contains(&name) {
            failed.push(name);
        }
    }
}

pub fn mark_browser_v20_blocked(name: &'static str) {
    if let Ok(mut guard) = v20_abe_lock().lock() {
        if !guard.contains(&name) {
            guard.push(name);
        }
    }
}

pub fn any_v20_blocked() -> bool {
    v20_abe_lock()
        .lock()
        .ok()
        .is_some_and(|list| !list.is_empty())
}

pub fn is_browser_dpapi_failed(name: &str) -> bool {
    dpapi_failed_lock()
        .lock()
        .ok()
        .is_some_and(|failed| failed.iter().any(|&b| b == name))
}

pub fn any_dpapi_failed() -> bool {
    dpapi_failed_lock()
        .lock()
        .ok()
        .is_some_and(|failed| !failed.is_empty())
}

pub fn is_dpapi_error(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("failed to decrypt with dpapi")
        || lower.contains("dpapi")
        || lower.contains("app-bound")
        || lower.contains("could not copy chrome cookie database")
        || lower.contains("could not decrypt")
}

pub fn is_auth_or_age_error(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("sign in to confirm your age")
        || lower.contains("age-restricted")
        || lower.contains("private video")
        || lower.contains("sign in to confirm")
        || lower.contains("not a bot")
        || lower.contains("members-only")
        || lower.contains("this video is available to this channel's members")
        || lower.contains("login required")
        || lower.contains("cookies are needed")
        || lower.contains("use --cookies-from-browser")
}

fn last_working_browser() -> Option<&'static str> {
    last_working_lock().lock().ok().and_then(|g| *g)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserCandidate {
    pub name: &'static str,
    pub ytdl_spec: String,
    pub cookies_file: Option<PathBuf>,
}

fn temp_cookies_root() -> PathBuf {
    env::temp_dir().join("kynex_browser_cookies")
}

pub fn cleanup_temp_cookies() {
    if let Ok(mut cache) = cached_candidates_lock().lock() {
        *cache = None;
    }
    if let Ok(mut failed) = dpapi_failed_lock().lock() {
        failed.clear();
    }
    if let Ok(mut v20) = v20_abe_lock().lock() {
        v20.clear();
    }
    let root = temp_cookies_root();
    if root.exists() {
        let _ = fs::remove_dir_all(&root);
    }
}

pub fn has_chrome_cookie_unlock_plugin() -> bool {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidates = [
                dir.join("yt-dlp-plugins").join("ChromeCookieUnlock"),
                dir.join("yt_dlp_plugins").join("ChromeCookieUnlock"),
                dir.join("ChromeCookieUnlock"),
            ];
            if candidates.iter().any(|p| p.exists()) {
                return true;
            }
        }
    }
    if let Some(appdata) = env::var_os("APPDATA").map(PathBuf::from) {
        let p = appdata
            .join("yt-dlp")
            .join("plugins")
            .join("ChromeCookieUnlock");
        if p.exists() {
            return true;
        }
    }
    false
}

#[cfg(windows)]
fn read_file_shared(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    use std::os::windows::fs::OpenOptionsExt;

    let mut file = fs::OpenOptions::new()
        .read(true)
        .share_mode(7)
        .open(path)
        .map_err(|e| {
            format!(
                "No se pudo abrir {} con lectura compartida: {e}",
                path.display()
            )
        })?;
    let mut out = Vec::new();
    file.read_to_end(&mut out)
        .map_err(|e| format!("Error leyendo {}: {e}", path.display()))?;
    Ok(out)
}

#[cfg(not(windows))]
fn read_file_shared(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("No se pudo leer {}: {e}", path.display()))
}

#[cfg(windows)]
fn dpapi_unprotect(encrypted: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptUnprotectData};

    let mut in_blob = CRYPT_INTEGER_BLOB {
        cbData: encrypted.len() as u32,
        pbData: encrypted.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptUnprotectData(
            &mut in_blob,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
            &mut out_blob,
        )
    };
    if ok == 0 {
        return Err(format!(
            "CryptUnprotectData falló: {}",
            std::io::Error::last_os_error()
        ));
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
    let res = slice.to_vec();
    unsafe {
        LocalFree(out_blob.pbData as _);
    }
    Ok(res)
}

#[cfg(not(windows))]
fn dpapi_unprotect(_encrypted: &[u8]) -> Result<Vec<u8>, String> {
    Err("DPAPI solo disponible en Windows".to_string())
}

fn read_chromium_master_key(user_data_dir: &Path) -> Result<Vec<u8>, String> {
    use base64::Engine;

    let local_state_path = user_data_dir.join("Local State");
    let raw_bytes = read_file_shared(&local_state_path)?;
    let json: serde_json::Value = serde_json::from_slice(&raw_bytes)
        .map_err(|e| format!("Local State JSON inválido: {e}"))?;
    let b64 = json
        .get("os_crypt")
        .and_then(|v| v.get("encrypted_key"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Falta os_crypt.encrypted_key en Local State".to_string())?;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("Base64 inválido en encrypted_key: {e}"))?;
    if !decoded.starts_with(b"DPAPI") {
        return Err("encrypted_key no tiene prefijo DPAPI".to_string());
    }
    dpapi_unprotect(&decoded[5..])
}

fn decrypt_chromium_cookie_value(master_key: &[u8], enc: &[u8]) -> Result<Option<String>, ()> {
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{Aes256Gcm, Nonce};

    if enc.starts_with(b"v20") {
        return Err(());
    }
    if (enc.starts_with(b"v10") || enc.starts_with(b"v11")) && enc.len() > 15 {
        let cipher = Aes256Gcm::new_from_slice(master_key).map_err(|_| ())?;
        let nonce = Nonce::from_slice(&enc[3..15]);
        let plain = cipher.decrypt(nonce, &enc[15..]).map_err(|_| ())?;
        if let Ok(s) = String::from_utf8(plain.clone()) {
            return Ok(Some(s));
        }
        if plain.len() > 32 {
            if let Ok(s) = String::from_utf8(plain[32..].to_vec()) {
                return Ok(Some(s));
            }
        }
        return Ok(None);
    }
    if let Ok(plain) = dpapi_unprotect(enc) {
        if let Ok(s) = String::from_utf8(plain) {
            return Ok(Some(s));
        }
    }
    Ok(None)
}

fn export_chromium_cookies_txt(
    browser_name: &'static str,
    user_data_dir: &Path,
    cookie_rel_paths: &[&str],
) -> Result<PathBuf, String> {
    use rusqlite::{Connection, OpenFlags};
    use std::fmt::Write;

    let cookie_rel = cookie_rel_paths
        .iter()
        .find(|rel| user_data_dir.join(rel).is_file())
        .copied()
        .ok_or_else(|| format!("No se encontró base de cookies para {browser_name}"))?;

    let src_cookie = user_data_dir.join(cookie_rel);
    let root = temp_cookies_root().join(browser_name);
    let _ = fs::create_dir_all(&root);

    let tmp_db = root.join(format!("cookies_{}.sqlite", std::process::id()));
    let db_bytes = read_file_shared(&src_cookie)?;
    fs::write(&tmp_db, db_bytes).map_err(|e| format!("No se pudo escribir DB temporal: {e}"))?;

    for ext in ["-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{ext}", src_cookie.display()));
        if sidecar.is_file() {
            if let Ok(bytes) = read_file_shared(&sidecar) {
                let _ = fs::write(PathBuf::from(format!("{}{ext}", tmp_db.display())), bytes);
            }
        }
    }

    let master_key = read_chromium_master_key(user_data_dir)?;
    let conn = Connection::open_with_flags(&tmp_db, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("SQLite error abriendo copia de cookies: {e}"))?;

    let mut stmt = conn
        .prepare("SELECT host_key, path, is_secure, expires_utc, name, value, encrypted_value FROM cookies")
        .map_err(|e| format!("SQLite prepare error: {e}"))?;

    let mut out_txt = String::from("# Netscape HTTP Cookie File\n");
    let mut exported = 0usize;
    let mut saw_v20 = false;

    let rows = stmt
        .query_map([], |row| {
            let host: String = row.get(0)?;
            let path: String = row.get(1)?;
            let is_secure: i64 = row.get(2)?;
            let expires_utc: i64 = row.get(3)?;
            let name: String = row.get(4)?;
            let value: String = row.get(5)?;
            let enc: Vec<u8> = row.get(6)?;
            Ok((host, path, is_secure, expires_utc, name, value, enc))
        })
        .map_err(|e| format!("SQLite query error: {e}"))?;

    for r in rows.flatten() {
        let (host, path, is_secure, expires_utc, name, value, enc) = r;
        let resolved_val = if !value.is_empty() {
            Some(value)
        } else if !enc.is_empty() {
            match decrypt_chromium_cookie_value(&master_key, &enc) {
                Ok(v) => v,
                Err(()) => {
                    saw_v20 = true;
                    None
                }
            }
        } else {
            None
        };

        let Some(val) = resolved_val else {
            continue;
        };
        if val.contains('\n') || val.contains('\r') || name.is_empty() || host.is_empty() {
            continue;
        }
        let include_sub = if host.starts_with('.') {
            "TRUE"
        } else {
            "FALSE"
        };
        let secure_flag = if is_secure != 0 { "TRUE" } else { "FALSE" };
        let unix_exp: i64 = if expires_utc > 11_644_473_600_000_000 {
            (expires_utc / 1_000_000) - 11_644_473_600
        } else {
            0
        };
        let _ = writeln!(
            out_txt,
            "{host}\t{include_sub}\t{path}\t{secure_flag}\t{unix_exp}\t{name}\t{val}"
        );
        exported += 1;
    }

    drop(stmt);
    drop(conn);
    let _ = fs::remove_file(&tmp_db);

    if exported == 0 && saw_v20 {
        mark_browser_v20_blocked(browser_name);
        return Err(format!(
            "{browser_name} usa App-Bound Encryption (v20) con el navegador abierto"
        ));
    }
    if exported == 0 {
        return Err(format!(
            "No se pudieron extraer cookies descifrables de {browser_name}"
        ));
    }

    let cookies_txt_path = root.join("cookies.txt");
    fs::write(&cookies_txt_path, out_txt)
        .map_err(|e| format!("No se pudo guardar cookies.txt temporal: {e}"))?;
    eprintln!(
        "[KYNEX] Cookies exportadas de {} ({} entradas) -> {}",
        browser_name,
        exported,
        cookies_txt_path.display()
    );
    Ok(cookies_txt_path)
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
    if !user_data_dir.is_dir() || is_browser_dpapi_failed(browser_name) {
        return None;
    }

    match export_chromium_cookies_txt(browser_name, user_data_dir, cookie_rel_paths) {
        Ok(cookies_txt) => {
            return Some(BrowserCandidate {
                name: browser_name,
                ytdl_spec: browser_name.to_string(),
                cookies_file: Some(cookies_txt),
            });
        }
        Err(err) => {
            eprintln!("[KYNEX] Extracción directa de cookies ({browser_name}): {err}");
        }
    }

    if has_chrome_cookie_unlock_plugin() {
        return Some(BrowserCandidate {
            name: browser_name,
            ytdl_spec: browser_name.to_string(),
            cookies_file: None,
        });
    }

    // Marca como no disponible en esta sesión para no repetir el bloqueo/error en cada video.
    mark_browser_dpapi_failed(browser_name);
    None
}

fn has_firefox_cookies(profiles_dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(profiles_dir) else {
        return false;
    };
    entries
        .flatten()
        .any(|entry| entry.path().is_dir() && entry.path().join("cookies.sqlite").is_file())
}

pub fn detect_browser_candidates() -> Vec<BrowserCandidate> {
    if let Ok(guard) = cached_candidates_lock().lock() {
        if let Some(ref cached) = *guard {
            return cached
                .iter()
                .filter(|c| !is_browser_dpapi_failed(c.name))
                .cloned()
                .collect();
        }
    }

    let mut candidates = Vec::new();

    let appdata = env::var_os("APPDATA").map(PathBuf::from);
    let local_appdata = env::var_os("LOCALAPPDATA").map(PathBuf::from);

    if let Some(ref roaming) = appdata {
        let ff_profiles = roaming.join("Mozilla").join("Firefox").join("Profiles");
        if has_firefox_cookies(&ff_profiles) {
            candidates.push(BrowserCandidate {
                name: "firefox",
                ytdl_spec: "firefox".to_string(),
                cookies_file: None,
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

    candidates.retain(|c| !is_browser_dpapi_failed(c.name));

    let default_browser = detect_windows_default_browser();
    let working_browser = last_working_browser();

    candidates.sort_by_key(|c| {
        if Some(c.name) == working_browser {
            0
        } else if Some(c.name) == default_browser {
            1
        } else {
            2
        }
    });

    if let Ok(mut guard) = cached_candidates_lock().lock() {
        *guard = Some(candidates.clone());
    }

    candidates
}

fn filter_candidates_for_choice(
    choice: CookieBrowser,
    all: Vec<BrowserCandidate>,
) -> Vec<BrowserCandidate> {
    match choice {
        CookieBrowser::None => Vec::new(),
        CookieBrowser::Auto => all,
        _ => {
            let Some(target) = choice.browser_id() else {
                return Vec::new();
            };
            all.into_iter()
                .filter(|c| c.name == target && !is_browser_dpapi_failed(c.name))
                .collect()
        }
    }
}

/// Versión no bloqueante para el hilo UI: devuelve caché si ya existe o `None` si falta precalentar.
pub fn get_cached_cookie_candidates(choice: CookieBrowser) -> Option<Vec<BrowserCandidate>> {
    if choice == CookieBrowser::None {
        return Some(Vec::new());
    }
    let guard = cached_candidates_lock().lock().ok()?;
    let cached = guard.as_ref()?.clone();
    Some(filter_candidates_for_choice(choice, cached))
}

/// Precalienta en segundo plano la extracción/caché de cookies sin bloquear la UI.
pub fn prewarm_in_background(choice: CookieBrowser) {
    if choice == CookieBrowser::None {
        return;
    }
    if get_cached_cookie_candidates(choice).is_some() {
        return;
    }
    std::thread::spawn(move || {
        let _ = resolve_cookie_candidates(choice);
    });
}

pub fn candidate_for_browser(browser_id: &str) -> Option<BrowserCandidate> {
    let target = browser_id.trim().to_ascii_lowercase();
    if is_browser_dpapi_failed(&target) {
        return None;
    }
    detect_browser_candidates()
        .into_iter()
        .find(|c| c.name == target)
}

pub fn resolve_cookie_candidates(choice: CookieBrowser) -> Vec<BrowserCandidate> {
    match choice {
        CookieBrowser::None => Vec::new(),
        CookieBrowser::Auto => detect_browser_candidates(),
        _ => choice
            .browser_id()
            .and_then(candidate_for_browser)
            .into_iter()
            .collect(),
    }
}

pub fn format_ytdl_raw_options(candidate: &BrowserCandidate) -> String {
    if let Some(ref cookies_file) = candidate.cookies_file {
        let clean = cookies_file.to_string_lossy().replace('\\', "/");
        format!("cookies={clean}")
    } else {
        format!("cookies-from-browser={}", candidate.ytdl_spec)
    }
}
