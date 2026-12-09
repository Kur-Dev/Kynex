use crate::streaming::StreamMetrics;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamQuality {
    Auto,
    Q1080,
    Q720,
    Q480,
    Q360,
}

impl StreamQuality {
    pub const ALL: [StreamQuality; 5] = [
        StreamQuality::Auto,
        StreamQuality::Q1080,
        StreamQuality::Q720,
        StreamQuality::Q480,
        StreamQuality::Q360,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StreamQuality::Auto => "Automático",
            StreamQuality::Q1080 => "1080p",
            StreamQuality::Q720 => "720p",
            StreamQuality::Q480 => "480p",
            StreamQuality::Q360 => "360p",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            StreamQuality::Auto => "Ajusta según tu conexión",
            StreamQuality::Q1080 => "Full HD",
            StreamQuality::Q720 => "HD",
            StreamQuality::Q480 => "Estándar",
            StreamQuality::Q360 => "Ahorro de datos",
        }
    }

    pub fn target_height(self) -> i64 {
        match self {
            StreamQuality::Auto | StreamQuality::Q1080 => 1080,
            StreamQuality::Q720 => 720,
            StreamQuality::Q480 => 480,
            StreamQuality::Q360 => 360,
        }
    }

    pub fn ytdl_format(self) -> &'static str {
        match self {
            StreamQuality::Auto | StreamQuality::Q1080 => {
                "bestvideo[height<=1080]+bestaudio/best[height<=1080]/best"
            }
            StreamQuality::Q720 => "bestvideo[height<=720]+bestaudio/best[height<=720]/best",
            StreamQuality::Q480 => "bestvideo[height<=480]+bestaudio/best[height<=480]/best",
            StreamQuality::Q360 => "bestvideo[height<=360]+bestaudio/best[height<=360]/best",
        }
    }

    fn step_down(self) -> Option<Self> {
        match self {
            StreamQuality::Auto | StreamQuality::Q1080 => Some(StreamQuality::Q720),
            StreamQuality::Q720 => Some(StreamQuality::Q480),
            StreamQuality::Q480 => Some(StreamQuality::Q360),
            StreamQuality::Q360 => None,
        }
    }

    fn step_up(self) -> Option<Self> {
        match self {
            StreamQuality::Q360 => Some(StreamQuality::Q480),
            StreamQuality::Q480 => Some(StreamQuality::Q720),
            StreamQuality::Q720 => Some(StreamQuality::Q1080),
            StreamQuality::Q1080 | StreamQuality::Auto => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct StreamQualityState {
    pub mode: StreamQuality,
    pub active_auto_tier: StreamQuality,
    buffer_stalls: u8,
    last_stall_at: Option<Instant>,
    healthy_since: Option<Instant>,
    last_switch_at: Instant,
}

impl Default for StreamQualityState {
    fn default() -> Self {
        Self {
            mode: StreamQuality::Auto,
            active_auto_tier: StreamQuality::Q1080,
            buffer_stalls: 0,
            last_stall_at: None,
            healthy_since: None,
            last_switch_at: Instant::now(),
        }
    }
}

impl StreamQualityState {
    pub fn reset_for_new_stream(&mut self) {
        self.active_auto_tier = match self.mode {
            StreamQuality::Auto => StreamQuality::Q1080,
            other => other,
        };
        self.buffer_stalls = 0;
        self.last_stall_at = None;
        self.healthy_since = None;
        self.last_switch_at = Instant::now();
    }

    pub fn set_mode(&mut self, mode: StreamQuality) {
        self.mode = mode;
        self.active_auto_tier = match mode {
            StreamQuality::Auto => StreamQuality::Q1080,
            other => other,
        };
        self.buffer_stalls = 0;
        self.last_stall_at = None;
        self.healthy_since = None;
        self.last_switch_at = Instant::now();
    }

    pub fn effective_tier(&self) -> StreamQuality {
        match self.mode {
            StreamQuality::Auto => self.active_auto_tier,
            other => other,
        }
    }

    pub fn button_label(&self) -> String {
        match self.mode {
            StreamQuality::Auto => format!("Auto · {}", self.active_auto_tier.label()),
            other => other.label().to_string(),
        }
    }

    pub fn ytdl_format(&self) -> &'static str {
        self.effective_tier().ytdl_format()
    }

    /// Evalúa el estado de red/caché y devuelve `Some(nuevo_nivel)` si en modo Automático
    /// conviene bajar calidad por cortes o subirla por conexión estable.
    pub fn on_metrics_tick(
        &mut self,
        metrics: StreamMetrics,
        is_playing: bool,
        is_live: bool,
    ) -> Option<StreamQuality> {
        if self.mode != StreamQuality::Auto || !is_playing {
            return None;
        }

        let now = Instant::now();
        // En directos (Kick/Twitch/Live), el borde en vivo suele tener <1.2s de buffer de forma normal.
        // Solo contar corte si realmente se pausó por caché, o en VOD tras el arranque inicial.
        let low_cache = if is_live {
            metrics.paused_for_cache
        } else {
            metrics.paused_for_cache
                || (now.duration_since(self.last_switch_at) >= Duration::from_secs(6)
                    && metrics.demuxer_cache_duration < 1.2)
        };

        if low_cache {
            self.healthy_since = None;
            let count_stall = match self.last_stall_at {
                Some(prev) if now.duration_since(prev) >= Duration::from_secs(2) => true,
                None => true,
                _ => false,
            };
            if count_stall {
                self.buffer_stalls = self.buffer_stalls.saturating_add(1);
                self.last_stall_at = Some(now);
            }

            if self.buffer_stalls >= 2
                && now.duration_since(self.last_switch_at) >= Duration::from_secs(12)
            {
                if let Some(lower) = self.active_auto_tier.step_down() {
                    self.active_auto_tier = lower;
                    self.buffer_stalls = 0;
                    self.last_switch_at = now;
                    return Some(lower);
                }
            }
            return None;
        }

        if let Some(last_stall) = self.last_stall_at {
            if now.duration_since(last_stall) >= Duration::from_secs(18) {
                self.buffer_stalls = 0;
            }
        }

        if metrics.demuxer_cache_duration >= 10.0 {
            let since = *self.healthy_since.get_or_insert(now);
            if now.duration_since(since) >= Duration::from_secs(25)
                && now.duration_since(self.last_switch_at) >= Duration::from_secs(30)
            {
                if let Some(higher) = self.active_auto_tier.step_up() {
                    self.active_auto_tier = higher;
                    self.healthy_since = Some(now);
                    self.last_switch_at = now;
                    return Some(higher);
                }
            }
        } else {
            self.healthy_since = None;
        }

        None
    }
}
