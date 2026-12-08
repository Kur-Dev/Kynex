use crate::config::AppConfig;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_ENTRIES: usize = 500;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlaybackProgress {
    pub path: String,
    pub position: f64,
    pub duration: f64,
    pub watched: bool,
    pub updated_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LastSession {
    pub media_path: String,
    pub playlist_paths: Vec<String>,
    pub playlist_index: Option<usize>,
    pub updated_at: u64,
}

#[derive(Clone, Debug)]
pub struct FolderProgressItem {
    pub title: String,
    pub watched: bool,
    pub position: f64,
    pub duration: f64,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaybackStore {
    entries: HashMap<String, PlaybackProgress>,
    last_session: Option<LastSession>,
}

fn normalize_key(path: &str) -> String {
    path.trim().to_ascii_lowercase()
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn is_in_credits_zone(position: f64, duration: f64) -> bool {
    if !duration.is_finite() || duration <= 1.0 || !position.is_finite() {
        return false;
    }
    let pos = position.clamp(0.0, duration);
    let ratio = (pos / duration).clamp(0.0, 1.0);
    let remaining = duration - pos;

    if duration > 4200.0 {
        remaining <= 300.0 || ratio >= 0.96
    } else if duration > 60.0 {
        remaining <= 25.0 || ratio >= 0.99
    } else {
        ratio >= 0.97
    }
}

impl PlaybackStore {
    fn store_path() -> PathBuf {
        AppConfig::app_dir().join("playback_history.json")
    }

    pub fn load() -> Self {
        let path = Self::store_path();
        let Ok(content) = fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str(&content).unwrap_or_default()
    }

    pub fn save(&mut self) {
        if self.entries.len() > MAX_ENTRIES {
            let mut items: Vec<(String, u64)> = self
                .entries
                .iter()
                .map(|(k, v)| (k.clone(), v.updated_at))
                .collect();
            items.sort_by_key(|(_, ts)| *ts);
            let to_remove = items.len().saturating_sub(MAX_ENTRIES);
            for (key, _) in items.into_iter().take(to_remove) {
                self.entries.remove(&key);
            }
        }

        let dir = AppConfig::app_dir();
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(Self::store_path(), json);
        }
    }

    pub fn set_last_session(
        &mut self,
        media_path: &str,
        playlist_paths: Vec<String>,
        playlist_index: Option<usize>,
    ) {
        self.last_session = Some(LastSession {
            media_path: media_path.to_string(),
            playlist_paths,
            playlist_index,
            updated_at: now_unix_secs(),
        });
    }

    pub fn last_session(&self) -> Option<&LastSession> {
        self.last_session.as_ref()
    }

    pub fn latest_index_for_paths(&self, paths: &[String]) -> Option<usize> {
        if let Some(ref session) = self.last_session {
            let session_key = normalize_key(&session.media_path);
            if let Some(idx) = paths.iter().position(|p| normalize_key(p) == session_key) {
                return Some(idx);
            }
        }
        paths
            .iter()
            .enumerate()
            .filter_map(|(idx, p)| {
                self.entries
                    .get(&normalize_key(p))
                    .map(|e| (idx, e.updated_at))
            })
            .max_by_key(|(_, ts)| *ts)
            .map(|(idx, _)| idx)
    }

    pub fn inspect_paths_progress(&self, paths: &[String]) -> Vec<FolderProgressItem> {
        let mut found = Vec::new();
        for p in paths {
            let Some(entry) = self.entries.get(&normalize_key(p)) else {
                continue;
            };
            let is_in_progress = !entry.watched
                && entry.duration > 10.0
                && entry.position >= 5.0
                && !is_in_credits_zone(entry.position, entry.duration);
            if entry.watched || is_in_progress {
                let title = Path::new(p)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(p.as_str())
                    .to_string();
                found.push(FolderProgressItem {
                    title,
                    watched: entry.watched,
                    position: entry.position,
                    duration: entry.duration,
                });
            }
        }
        found
    }

    pub fn reset_paths_progress(&mut self, paths: &[String]) {
        for p in paths {
            self.entries.remove(&normalize_key(p));
        }
        if let Some(ref session) = self.last_session {
            let sk = normalize_key(&session.media_path);
            if paths.iter().any(|p| normalize_key(p) == sk) {
                self.last_session = None;
            }
        }
    }

    pub fn record_progress(&mut self, path: &str, position: f64, duration: f64) {
        if !duration.is_finite() || duration <= 1.0 || !position.is_finite() {
            return;
        }
        let pos = position.clamp(0.0, duration);
        let is_finished = is_in_credits_zone(pos, duration);

        let key = normalize_key(path);
        let entry = PlaybackProgress {
            path: path.to_string(),
            position: if is_finished { duration } else { pos },
            duration,
            watched: is_finished,
            updated_at: now_unix_secs(),
        };
        self.entries.insert(key, entry);
    }

    pub fn mark_watched(&mut self, path: &str, duration: f64) {
        if !duration.is_finite() || duration <= 1.0 {
            return;
        }
        let key = normalize_key(path);
        let entry = PlaybackProgress {
            path: path.to_string(),
            position: duration,
            duration,
            watched: true,
            updated_at: now_unix_secs(),
        };
        self.entries.insert(key, entry);
    }

    pub fn reset_progress(&mut self, path: &str, duration: f64) {
        let key = normalize_key(path);
        let entry = PlaybackProgress {
            path: path.to_string(),
            position: 0.0,
            duration: duration.max(0.0),
            watched: false,
            updated_at: now_unix_secs(),
        };
        self.entries.insert(key, entry);
    }

    pub fn resume_position(&self, path: &str) -> Option<f64> {
        let entry = self.entries.get(&normalize_key(path))?;
        if entry.watched || entry.duration <= 10.0 {
            return None;
        }
        if entry.position >= 5.0 && !is_in_credits_zone(entry.position, entry.duration) {
            Some(entry.position)
        } else {
            None
        }
    }

    pub fn progress_for(&self, path: &str) -> Option<(f64, bool)> {
        let entry = self.entries.get(&normalize_key(path))?;
        if entry.duration <= 1.0 {
            return None;
        }
        let ratio = (entry.position / entry.duration).clamp(0.0, 1.0);
        Some((ratio, entry.watched))
    }
}
