use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const TWITCH_GQL_CLIENT_ID: &str = "kimne78kx3ncx6brgo4mv6wki5h1ko";
const DESKTOP_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

pub struct TwitchHlsProxy {
    port: u16,
    stop_flag: Arc<AtomicBool>,
    ad_active: Arc<AtomicBool>,
}

impl Drop for TwitchHlsProxy {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(format!("127.0.0.1:{}", self.port));
    }
}

impl TwitchHlsProxy {
    pub fn start() -> Option<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").ok()?;
        let port = listener.local_addr().ok()?.port();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let ad_active = Arc::new(AtomicBool::new(false));

        let stop_clone = Arc::clone(&stop_flag);
        let ad_clone = Arc::clone(&ad_active);

        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(6))
            .timeout_read(Duration::from_secs(10))
            .build();

        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stop_clone.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(mut conn) = stream else {
                    continue;
                };
                if stop_clone.load(Ordering::Relaxed) {
                    break;
                }
                let agent_c = agent.clone();
                let ad_c = Arc::clone(&ad_clone);
                std::thread::spawn(move || {
                    handle_connection(&mut conn, port, &agent_c, &ad_c);
                });
            }
        });

        Some(Self {
            port,
            stop_flag,
            ad_active,
        })
    }

    pub fn proxied_url(&self, target_m3u8: &str) -> String {
        format!(
            "http://127.0.0.1:{}/playlist.m3u8?url={}",
            self.port,
            percent_encode(target_m3u8)
        )
    }

    pub fn twitch_channel_url(&self, channel: &str) -> String {
        format!(
            "http://127.0.0.1:{}/twitch/{}.m3u8",
            self.port,
            percent_encode(&channel.to_ascii_lowercase())
        )
    }

    pub fn is_ad_active(&self) -> bool {
        self.ad_active.load(Ordering::Relaxed)
    }
}

fn fetch_twitch_via_ytdlp(agent: &ureq::Agent, channel: &str) -> Option<(String, String)> {
    let channel_url = format!("https://www.twitch.tv/{channel}");
    let mut cmd = Command::new("yt-dlp");
    cmd.args([
        "-g",
        "--no-playlist",
        "--no-warnings",
        "--socket-timeout",
        "10",
        &channel_url,
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let m3u8_url = stdout
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("http://") || line.starts_with("https://"))?
        .to_string();

    let resp = agent
        .get(&m3u8_url)
        .set("User-Agent", DESKTOP_UA)
        .set("Origin", "https://www.twitch.tv")
        .set("Referer", "https://www.twitch.tv/")
        .call()
        .ok()?;

    let body = resp.into_string().ok()?;
    if body.contains("#EXTM3U") {
        Some((m3u8_url, body))
    } else {
        None
    }
}

fn fetch_twitch_usher_m3u8(agent: &ureq::Agent, channel: &str) -> Option<(String, String)> {
    for player_type in ["embed", "site"] {
        let gql_body = serde_json::json!({
            "operationName": "PlaybackAccessToken_Template",
            "query": "query PlaybackAccessToken_Template($login: String!, $isLive: Boolean!, $vodID: ID!, $isVod: Boolean!, $playerType: String!) { streamPlaybackAccessToken(channelName: $login, params: {platform: \"web\", playerBackend: \"mediaplayer\", playerType: $playerType}) @include(if: $isLive) { value signature } videoPlaybackAccessToken(id: $vodID, params: {platform: \"web\", playerBackend: \"mediaplayer\", playerType: $playerType}) @include(if: $isVod) { value signature } }",
            "variables": {
                "isLive": true,
                "login": channel,
                "isVod": false,
                "vodID": "",
                "playerType": player_type
            }
        });

        let Ok(gql_resp) = agent
            .post("https://gql.twitch.tv/gql")
            .set("Client-ID", TWITCH_GQL_CLIENT_ID)
            .set("Content-Type", "application/json")
            .set("User-Agent", DESKTOP_UA)
            .set("Origin", "https://www.twitch.tv")
            .set("Referer", "https://www.twitch.tv/")
            .send_string(&gql_body.to_string())
        else {
            continue;
        };

        let Ok(gql_text) = gql_resp.into_string() else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<Value>(&gql_text) else {
            continue;
        };
        let token_obj = &json["data"]["streamPlaybackAccessToken"];
        let Some(token_val) = token_obj.get("value").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(sig) = token_obj.get("signature").and_then(|v| v.as_str()) else {
            continue;
        };

        let usher_url = format!(
            "https://usher.ttvnw.net/api/channel/hls/{channel}.m3u8?allow_source=true&fast_bread=true&player_backend=mediaplayer&sig={}&token={}",
            percent_encode(sig),
            percent_encode(token_val)
        );

        let Ok(usher_resp) = agent
            .get(&usher_url)
            .set("User-Agent", DESKTOP_UA)
            .set("Origin", "https://www.twitch.tv")
            .set("Referer", "https://www.twitch.tv/")
            .call()
        else {
            continue;
        };
        if let Ok(m3u8) = usher_resp.into_string() {
            if m3u8.contains("#EXTM3U") {
                return Some((usher_url, m3u8));
            }
        }
    }

    fetch_twitch_via_ytdlp(agent, channel)
}

fn handle_connection(
    stream: &mut TcpStream,
    port: u16,
    agent: &ureq::Agent,
    ad_active: &Arc<AtomicBool>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(4)));
    let Ok(clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(clone);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() {
        return;
    }

    // Drenar los headers HTTP restantes para evitar TCP RST en Windows al cerrar el socket
    let mut header_line = String::new();
    loop {
        header_line.clear();
        match reader.read_line(&mut header_line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                if header_line == "\r\n" || header_line == "\n" {
                    break;
                }
            }
        }
    }

    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_string();

    if let Some(rest) = path.strip_prefix("/twitch/") {
        let channel = rest
            .trim_end_matches(".m3u8")
            .split('?')
            .next()
            .unwrap_or_default();
        let channel_dec = percent_decode(channel).to_ascii_lowercase();
        let Some((usher_url, m3u8_body)) = fetch_twitch_usher_m3u8(agent, &channel_dec) else {
            write_http_error(stream, "502 Bad Gateway", "Twitch stream unavailable");
            return;
        };
        let (filtered, saw_ad, is_master) = filter_and_rewrite_m3u8(&m3u8_body, &usher_url, port);
        if !is_master {
            ad_active.store(saw_ad, Ordering::Relaxed);
        }
        write_m3u8_ok(stream, &filtered);
        return;
    }

    let Some(encoded_target) = path.split("url=").nth(1) else {
        write_http_error(stream, "400 Bad Request", "Missing url parameter");
        return;
    };
    let target_url = percent_decode(encoded_target);
    if !target_url.starts_with("http://") && !target_url.starts_with("https://") {
        write_http_error(stream, "400 Bad Request", "Invalid target URL");
        return;
    }

    let Ok(resp) = agent
        .get(&target_url)
        .set("User-Agent", DESKTOP_UA)
        .set("Origin", "https://www.twitch.tv")
        .set("Referer", "https://www.twitch.tv/")
        .call()
    else {
        write_http_error(stream, "502 Bad Gateway", "Failed to fetch upstream m3u8");
        return;
    };

    let Ok(body) = resp.into_string() else {
        write_http_error(stream, "502 Bad Gateway", "Invalid m3u8 body");
        return;
    };

    let (filtered, saw_ad, is_master) = filter_and_rewrite_m3u8(&body, &target_url, port);
    if !is_master {
        ad_active.store(saw_ad, Ordering::Relaxed);
    }
    write_m3u8_ok(stream, &filtered);
}

fn write_m3u8_ok(stream: &mut TcpStream, body: &str) {
    let bytes = body.as_bytes();
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(bytes);
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Write);
}

fn write_http_error(stream: &mut TcpStream, status: &str, msg: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{msg}",
        msg.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Write);
}

fn filter_and_rewrite_m3u8(body: &str, base_url: &str, port: u16) -> (String, bool, bool) {
    let is_master = body.contains("#EXT-X-STREAM-INF");
    let lines: Vec<&str> = body.lines().collect();
    let mut out = Vec::with_capacity(lines.len());
    let mut saw_ad = false;
    let mut skip_next_uri = false;

    for (idx, &raw_line) in lines.iter().enumerate() {
        let line = raw_line.trim_end_matches('\r');

        if skip_next_uri {
            if !line.is_empty() && !line.starts_with('#') {
                skip_next_uri = false;
                continue;
            }
            if !line.starts_with('#') {
                skip_next_uri = false;
            }
        }

        let lower = line.to_ascii_lowercase();

        if lower.starts_with("#ext-x-daterange:")
            && (lower.contains("twitch-stitched-ad")
                || lower.contains("stitched-ad")
                || lower.contains("scte35"))
        {
            saw_ad = true;
            continue;
        }

        if lower.starts_with("#ext-x-scte35") {
            saw_ad = true;
            continue;
        }

        if lower.starts_with("#extinf:") {
            let next_uri = lines
                .get(idx + 1)
                .map(|s| s.trim_end_matches('\r').to_ascii_lowercase())
                .unwrap_or_default();
            let is_ad_inf = lower.contains("amazon")
                || lower.contains("stitched-ad")
                || lower.contains("advertisement")
                || next_uri.contains("stitched-ad")
                || next_uri.contains("/ad/");
            if is_ad_inf {
                saw_ad = true;
                skip_next_uri = true;
                continue;
            }
            out.push(line.to_string());
            continue;
        }

        if !line.is_empty() && !line.starts_with('#') {
            let abs_url = resolve_url(base_url, line);
            if is_master || abs_url.to_ascii_lowercase().contains(".m3u8") {
                out.push(format!(
                    "http://127.0.0.1:{port}/playlist.m3u8?url={}",
                    percent_encode(&abs_url)
                ));
            } else {
                out.push(abs_url);
            }
            continue;
        }

        out.push(line.to_string());
    }

    (out.join("\n") + "\n", saw_ad, is_master)
}

fn resolve_url(base: &str, rel: &str) -> String {
    if rel.starts_with("http://") || rel.starts_with("https://") {
        return rel.to_string();
    }
    let clean_base = base.split(['?', '#']).next().unwrap_or(base);
    if rel.starts_with('/') {
        if let Some(scheme_end) = clean_base.find("://") {
            let after_scheme = &clean_base[scheme_end + 3..];
            if let Some(host_end) = after_scheme.find('/') {
                let origin = &clean_base[..scheme_end + 3 + host_end];
                return format!("{origin}{rel}");
            }
        }
        return rel.to_string();
    }
    if let Some(last_slash) = clean_base.rfind('/') {
        format!("{}/{rel}", &clean_base[..last_slash])
    } else {
        rel.to_string()
    }
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
