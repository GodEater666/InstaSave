//! # InstaSave Core
//!
//! Ядро приложения для скачивания **публичных** видео Instagram без авторизации
//! и без cookies. Реализует гибридный подход:
//!
//! 1. Прямой парсинг публичной страницы (embed → OG → JSON) — модуль [`parser`].
//! 2. Вызов `yt-dlp` без cookies — модуль [`ytdlp`].
//! 3. Загрузка потоков и склейка через FFmpeg — модуль [`download`].
//! 4. Сетевой слой (прокси, retry, rate limit, ротация UA) — модуль [`network`].
//!
//! Ядро не содержит кода авторизации: невозможно передать cookies/логин/пароль,
//! такого API просто нет. Это гарантия соблюдения ограничения «без авторизации».

pub mod download;
pub mod error;
pub mod models;
pub mod network;
pub mod parser;
pub mod ytdlp;

pub use error::{CoreError, Result};
pub use models::{DownloadProgress, MediaInfo, MediaKind};

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Высокоуровневый сценарий: попытаться получить медиа всеми доступными способами
/// (без cookies) и сообщить, требуется ли вход.
///
/// Порядок: `yt-dlp` → `embed` → `OG`. При вездесущем login-wall возвращает
/// [`CoreError::LoginWall`].
pub async fn resolve(url: &str, cfg: &network::NetworkConfig) -> Result<MediaInfo> {
    use tracing::info;

    // 1) yt-dlp (если доступен) — даёт лучшие форматы.
    if let Some(bin) = ytdlp::YtDlp::locate() {
        match ytdlp::YtDlp::new(bin).probe(url, cfg.proxy.as_deref()).await {
            Ok(info) => {
                info!("извлечено через yt-dlp: {}", info.shortcode);
                return Ok(info);
            }
            Err(e) => info!("yt-dlp не смог: {e}"),
        }
    }

    // 2) Прямой парсинг публичной страницы.
    parser::instagram::extract(url, cfg).await
}

/// Высокоуровневый сценарий скачивания.
///
/// Порядок:
/// 1. `yt-dlp` (если доступен) — скачивает целиком (video+audio+merge) через
///    **тот же прокси**, что и извлечение. Единая сессия и единый egress-IP —
///    поэтому достаточно **одного прокси**, VPN не требуется.
/// 2. Fallback — прямое извлечение ([`resolve`]) и загрузка потоков через
///    `reqwest` (также с прокси).
pub async fn download_to(
    url: &str,
    out_dir: &Path,
    cfg: &network::NetworkConfig,
    on_progress: download::manager::ProgressFn,
) -> Result<PathBuf> {
    // 1) yt-dlp — единый путь загрузки через прокси.
    if let Some(bin) = ytdlp::YtDlp::locate() {
        let stem = parser::instagram::shortcode_from_url(url)
            .map(|(c, _)| c)
            .unwrap_or_else(|| "media".to_string());
        let progress = Arc::clone(&on_progress);
        let result = ytdlp::YtDlp::new(bin)
            .download(url, out_dir, &stem, cfg.proxy.as_deref(), move |line| {
                if let Some(prog) = ytdlp::parse_progress_line(line) {
                    progress(prog);
                }
            })
            .await;
        match result {
            Ok(path) => return Ok(path),
            Err(e) => {
                tracing::info!("yt-dlp download не удался ({e}); fallback на прямой парсинг")
            }
        }
    }

    // 2) Fallback: прямой парсинг + reqwest (с прокси).
    let info = resolve(url, cfg).await?;
    let video_url = info.video_url.clone().ok_or(CoreError::MediaNotFound)?;
    let plan = download::DownloadPlan {
        video_url,
        audio_url: info.audio_url.clone(),
        file_stem: info.shortcode.clone(),
        thumb_url: info.thumbnail_url.clone(),
    };
    download::download_media(&plan, out_dir, cfg, on_progress).await
}
