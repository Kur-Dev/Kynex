use std::collections::HashSet;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaylistItem {
    pub path: String,
    pub title: String,
    pub ephemeral: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopMode {
    Off,
    All,
    One,
}

impl LoopMode {
    pub fn next(self) -> Self {
        match self {
            LoopMode::Off => LoopMode::All,
            LoopMode::All => LoopMode::One,
            LoopMode::One => LoopMode::Off,
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            LoopMode::Off => "Repetir: No",
            LoopMode::All => "Repetir: Lista",
            LoopMode::One => "Repetir: Uno",
        }
    }
}

pub struct PlaylistState {
    pub items: Vec<PlaylistItem>,
    pub current_index: Option<usize>,
    pub loop_mode: LoopMode,
    pub shuffle: bool,
    shuffle_seed: u64,
    history: Vec<usize>,
}

impl Default for PlaylistState {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            current_index: None,
            loop_mode: LoopMode::Off,
            shuffle: false,
            shuffle_seed: 0x9e37_79b9_7f4a_7c15,
            history: Vec::new(),
        }
    }
}

pub fn is_video_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "mp4"
                    | "mkv"
                    | "avi"
                    | "mov"
                    | "wmv"
                    | "flv"
                    | "webm"
                    | "m4v"
                    | "mpg"
                    | "mpeg"
                    | "ts"
                    | "m2ts"
                    | "3gp"
                    | "ogv"
            )
        })
        .unwrap_or(false)
}

fn file_title(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Video")
        .to_string()
}

fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();

    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(ac), Some(bc)) => {
                if ac.is_ascii_digit() && bc.is_ascii_digit() {
                    let mut an: u64 = 0;
                    while let Some(c) = ai.peek().copied() {
                        if c.is_ascii_digit() {
                            an = an
                                .saturating_mul(10)
                                .saturating_add((c as u8 - b'0') as u64);
                            ai.next();
                        } else {
                            break;
                        }
                    }
                    let mut bn: u64 = 0;
                    while let Some(c) = bi.peek().copied() {
                        if c.is_ascii_digit() {
                            bn = bn
                                .saturating_mul(10)
                                .saturating_add((c as u8 - b'0') as u64);
                            bi.next();
                        } else {
                            break;
                        }
                    }
                    let ord = an.cmp(&bn);
                    if ord != std::cmp::Ordering::Equal {
                        return ord;
                    }
                } else {
                    let al = ac.to_ascii_lowercase();
                    let bl = bc.to_ascii_lowercase();
                    let ord = al.cmp(&bl);
                    if ord != std::cmp::Ordering::Equal {
                        return ord;
                    }
                    ai.next();
                    bi.next();
                }
            }
        }
    }
}

fn collect_videos_recursive(dir: &Path, depth: usize, out: &mut Vec<PlaylistItem>) {
    if depth > 12 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_videos_recursive(&p, depth + 1, out);
        } else if p.is_file() && is_video_extension(&p) {
            out.push(PlaylistItem {
                path: p.to_string_lossy().to_string(),
                title: file_title(&p),
                ephemeral: false,
            });
        }
    }
}

pub fn collect_paths_from_inputs(paths: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for raw in paths {
        let p = Path::new(raw);
        if p.is_dir() {
            let mut dir_items = Vec::new();
            collect_videos_recursive(p, 0, &mut dir_items);
            dir_items.sort_by(|a, b| natural_cmp(&a.path, &b.path));
            for item in dir_items {
                if seen.insert(item.path.clone()) {
                    out.push(item.path);
                }
            }
        } else if p.is_file() && is_video_extension(p) {
            let norm = p.to_string_lossy().to_string();
            if seen.insert(norm.clone()) {
                out.push(norm);
            }
        }
    }

    out
}

impl PlaylistState {
    pub fn load_folder_for_file(&mut self, file_path: &str) {
        let target = Path::new(file_path);
        let target_norm = target.to_string_lossy().to_string();

        if let Some(idx) = self.items.iter().position(|it| it.path == target_norm) {
            self.current_index = Some(idx);
            return;
        }

        self.history.clear();

        let Some(parent) = target.parent() else {
            self.items = vec![PlaylistItem {
                path: target_norm,
                title: file_title(target),
                ephemeral: false,
            }];
            self.current_index = Some(0);
            return;
        };

        let mut found: Vec<PlaylistItem> = Vec::new();
        if let Ok(entries) = fs::read_dir(parent) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && is_video_extension(&p) {
                    found.push(PlaylistItem {
                        path: p.to_string_lossy().to_string(),
                        title: file_title(&p),
                        ephemeral: false,
                    });
                }
            }
        }

        if !found.iter().any(|it| it.path == target_norm) {
            found.push(PlaylistItem {
                path: target_norm.clone(),
                title: file_title(target),
                ephemeral: false,
            });
        }

        found.sort_by(|a, b| natural_cmp(&a.title, &b.title));
        let idx = found
            .iter()
            .position(|it| it.path == target_norm)
            .unwrap_or(0);
        self.items = found;
        self.current_index = Some(idx);
    }

    pub fn load_folder_recursive(&mut self, dir: &Path) {
        let mut found: Vec<PlaylistItem> = Vec::new();
        collect_videos_recursive(dir, 0, &mut found);
        found.sort_by(|a, b| natural_cmp(&a.path, &b.path));
        self.history.clear();
        self.items = found;
        self.current_index = if self.items.is_empty() { None } else { Some(0) };
    }

    pub fn add_paths(&mut self, paths: &[String]) {
        let mut existing: HashSet<String> = self.items.iter().map(|i| i.path.clone()).collect();
        let mut collected: Vec<PlaylistItem> = Vec::new();

        for raw in paths {
            let p = Path::new(raw);
            if p.is_dir() {
                let mut dir_items = Vec::new();
                collect_videos_recursive(p, 0, &mut dir_items);
                dir_items.sort_by(|a, b| natural_cmp(&a.path, &b.path));
                collected.extend(dir_items);
            } else if p.is_file() && is_video_extension(p) {
                collected.push(PlaylistItem {
                    path: p.to_string_lossy().to_string(),
                    title: file_title(p),
                    ephemeral: false,
                });
            }
        }

        for item in collected {
            if existing.insert(item.path.clone()) {
                self.items.push(item);
            }
        }

        if self.current_index.is_none() && !self.items.is_empty() {
            self.current_index = Some(0);
        }
    }

    pub fn add_or_select_stream(&mut self, url: &str, title: String) {
        if let Some(existing_idx) = self.items.iter().position(|it| it.path == url) {
            self.current_index = Some(existing_idx);
            return;
        }
        self.items.push(PlaylistItem {
            path: url.to_string(),
            title,
            ephemeral: false,
        });
        self.current_index = Some(self.items.len() - 1);
    }

    pub fn enqueue_stream_without_selecting(&mut self, url: &str, title: String) -> bool {
        if self.items.iter().any(|it| it.path == url) {
            return false;
        }
        self.items.push(PlaylistItem {
            path: url.to_string(),
            title,
            ephemeral: false,
        });
        true
    }

    pub fn update_stream_title(&mut self, url: &str, new_title: String) -> bool {
        if new_title.trim().is_empty() {
            return false;
        }
        let mut changed = false;
        for item in &mut self.items {
            if item.path == url && item.title != new_title {
                item.title = new_title.clone();
                changed = true;
            }
        }
        changed
    }

    pub fn prepend_ephemeral(&mut self, path: &str) {
        let p = Path::new(path);
        let norm = p.to_string_lossy().to_string();
        if let Some(existing_idx) = self.items.iter().position(|it| it.path == norm) {
            self.current_index = Some(existing_idx);
            return;
        }
        self.items.insert(
            0,
            PlaylistItem {
                path: norm,
                title: file_title(p),
                ephemeral: true,
            },
        );
        self.current_index = Some(0);
        self.history.clear();
    }

    pub fn switch_to_index(&mut self, mut idx: usize) -> Option<String> {
        if idx >= self.items.len() {
            return None;
        }
        let target_path = self.items[idx].path.clone();
        let mut i = 0;
        while i < self.items.len() {
            if i != idx && self.items[i].ephemeral {
                self.items.remove(i);
                if i < idx {
                    idx -= 1;
                }
            } else {
                i += 1;
            }
        }
        self.current_index = Some(idx);
        Some(target_path)
    }

    pub fn remove_at(&mut self, idx: usize) {
        if idx >= self.items.len() {
            return;
        }
        self.items.remove(idx);
        self.history.clear();
        if self.items.is_empty() {
            self.current_index = None;
            return;
        }
        if let Some(cur) = self.current_index {
            if idx < cur {
                self.current_index = Some(cur - 1);
            } else if idx == cur {
                self.current_index = Some(cur.min(self.items.len() - 1));
            }
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.current_index = None;
        self.history.clear();
    }

    #[allow(dead_code)]
    pub fn has_next(&self) -> bool {
        let len = self.items.len();
        if len == 0 {
            return false;
        }
        if self.shuffle && len > 1 {
            return true;
        }
        let cur = self.current_index.unwrap_or(0);
        cur + 1 < len || self.loop_mode == LoopMode::All
    }

    #[allow(dead_code)]
    pub fn has_prev(&self) -> bool {
        let len = self.items.len();
        if len == 0 {
            return false;
        }
        if self.shuffle && len > 1 {
            return true;
        }
        let cur = self.current_index.unwrap_or(0);
        cur > 0 || self.loop_mode == LoopMode::All
    }

    fn random_other(&mut self, cur: usize, len: usize) -> usize {
        self.shuffle_seed = self
            .shuffle_seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let mut next = (self.shuffle_seed as usize) % len;
        if next == cur {
            next = (cur + 1) % len;
        }
        next
    }

    pub fn next_index(&mut self, auto_advance: bool) -> Option<usize> {
        let len = self.items.len();
        if len == 0 {
            return None;
        }
        let cur = self.current_index.unwrap_or(0);

        if auto_advance && self.loop_mode == LoopMode::One {
            return Some(cur);
        }

        if self.shuffle && len > 1 {
            self.history.push(cur);
            if self.history.len() > 64 {
                self.history.remove(0);
            }
            return Some(self.random_other(cur, len));
        }

        if cur + 1 < len {
            Some(cur + 1)
        } else if self.loop_mode == LoopMode::All {
            Some(0)
        } else {
            None
        }
    }

    pub fn prev_index(&mut self) -> Option<usize> {
        let len = self.items.len();
        if len == 0 {
            return None;
        }
        let cur = self.current_index.unwrap_or(0);

        if self.shuffle && len > 1 {
            while let Some(prev) = self.history.pop() {
                if prev < len && prev != cur {
                    return Some(prev);
                }
            }
            return Some(self.random_other(cur, len));
        }

        if cur > 0 {
            Some(cur - 1)
        } else if self.loop_mode == LoopMode::All {
            Some(len - 1)
        } else {
            None
        }
    }
}
