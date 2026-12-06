//! Общие модели данных ядра.

use serde::{Deserialize, Serialize};

/// Тип публикации Instagram.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    /// Reels (`/reel/{code}/`).
    Reel,
    /// Пост (`/p/{code}/`).
    Post,
    /// IGTV (`/tv/{code}/`).
    Igtv,
    Unknown,
}

impl MediaKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            MediaKind::Reel => "reel",
            MediaKind::Post => "post",
            MediaKind::Igtv => "igtv",
            MediaKind::Unknown => "unknown",
        }
    }
}

/// Результат извлечения медиа из публичной страницы.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaInfo {
    pub shortcode: String,
    pub kind: MediaKind,
    /// Прямая ссылка на видео-поток (если найден).
    pub video_url: Option<String>,
    /// Ссылка на отдельный аудио-поток (для DASH, если доступен).
    pub audio_url: Option<String>,
    /// Превью-картинка.
    pub thumbnail_url: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub is_video: bool,
    /// Откуда извлечено: `"embed"`, `"og"`, `"json"`, `"yt-dlp"`.
    pub source: String,
    /// Требуется ли вход (login-wall).
    pub requires_login: bool,
}

impl MediaInfo {
    pub fn placeholder(shortcode: String, kind: MediaKind, requires_login: bool) -> Self {
        Self {
            shortcode,
            kind,
            video_url: None,
            audio_url: None,
            thumbnail_url: None,
            width: None,
            height: None,
            is_video: false,
            source: String::new(),
            requires_login,
        }
    }
}

/// Прогресс загрузки.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    /// 0.0..=100.0
    pub percent: f64,
    pub speed_bps: Option<f64>,
    pub eta_secs: Option<u64>,
}

impl DownloadProgress {
    pub fn from_bytes(downloaded: u64, total: Option<u64>) -> Self {
        let percent = match total {
            Some(t) if t > 0 => (downloaded as f64 / t as f64) * 100.0,
            _ => 0.0,
        };
        Self {
            downloaded_bytes: downloaded,
            total_bytes: total,
            percent,
            speed_bps: None,
            eta_secs: None,
        }
    }
}
