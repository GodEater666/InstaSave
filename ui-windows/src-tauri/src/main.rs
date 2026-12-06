//! Windows-приложение InstaSave на Tauri.
//!
//! UI вызывает три команды:
//! * `extract`     — извлечь медиа из публичной ссылки (без cookies);
//! * `download`    — скачать в выбранную папку с прогрессом;
//! * `pick_folder` — нативный диалог выбора папки.
//!
//! Никаких команд авторизации/передачи cookies здесь нет — принципиально.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use instasave_core::download_to;
use instasave_core::network::NetworkConfig;
use instasave_core::{resolve, DownloadProgress, MediaInfo};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::Emitter;
use tauri_plugin_dialog::DialogExt;

/// Извлечь информацию о медиа без скачивания.
#[tauri::command]
async fn extract(url: String, proxy: Option<String>) -> Result<MediaInfo, String> {
    let cfg = NetworkConfig {
        proxy,
        ..Default::default()
    };
    resolve(&url, &cfg).await.map_err(|e| e.user_message())
}

/// Нативный диалог выбора папки сохранения.
#[tauri::command]
fn pick_folder(app: tauri::AppHandle) -> Option<String> {
    app.dialog()
        .file()
        .blocking_pick_folder()
        .map(|p| p.to_string())
}

/// Папка сохранения по умолчанию (кросс-платформенно).
///
/// * Windows: `%USERPROFILE%\Videos\InstaSave`
/// * Linux:   `$XDG_VIDEOS_DIR/InstaSave`, иначе `$HOME/Videos/InstaSave`
/// * macOS:   `$HOME/Movies/InstaSave`
#[tauri::command]
fn default_save_dir() -> Option<String> {
    default_save_dir_impl().map(|p| p.to_string_lossy().to_string())
}

/// Платформенная реализация выбора папки по умолчанию.
fn default_save_dir_impl() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let home = std::env::var_os("USERPROFILE")?;
        if home.is_empty() {
            return None;
        }
        Some(PathBuf::from(home).join("Videos").join("InstaSave"))
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // Уважаем XDG-переменную, если она задана; иначе — ~/Videos/InstaSave.
        let videos = std::env::var_os("XDG_VIDEOS_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let base = videos.or_else(|| {
            let home = std::env::var_os("HOME")?;
            if home.is_empty() {
                return None;
            }
            Some(PathBuf::from(home).join("Videos"))
        })?;
        Some(base.join("InstaSave"))
    }

    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        if home.is_empty() {
            return None;
        }
        Some(PathBuf::from(home).join("Movies").join("InstaSave"))
    }
}

/// Скачать медиа в указанную папку, отправляя прогресс во фронтенд.
#[tauri::command]
async fn download(
    app: tauri::AppHandle,
    url: String,
    out_dir: String,
    proxy: Option<String>,
) -> Result<String, String> {
    let cfg = NetworkConfig {
        proxy,
        ..Default::default()
    };

    let app_handle = app.clone();
    let on_progress = Arc::new(move |p: DownloadProgress| {
        let _ = app_handle.emit("download-progress", p);
    });

    // Единый путь ядра: сначала yt-dlp (с прокси), затем fallback на
    // прямой парсинг + reqwest. Достаточно одного прокси — VPN не нужен.
    let path = download_to(&url, &PathBuf::from(&out_dir), &cfg, on_progress)
        .await
        .map_err(|e| e.user_message())?;

    Ok(path.to_string_lossy().to_string())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            extract,
            download,
            pick_folder,
            default_save_dir
        ])
        .run(tauri::generate_context!())
        .expect("ошибка запуска приложения Tauri");
}
