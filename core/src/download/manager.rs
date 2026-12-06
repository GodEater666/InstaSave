//! Менеджер загрузок: потоковая загрузка с отчётом о прогрессе.

use crate::download::ffmpeg;
use crate::error::{CoreError, Result};
use crate::models::DownloadProgress;
use crate::network::client::build_client;
use crate::network::NetworkConfig;
use futures::StreamExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::AsyncWriteExt;

/// План загрузки: один (progressive) или два (DASH) потока.
#[derive(Debug, Clone)]
pub struct DownloadPlan {
    pub video_url: String,
    pub audio_url: Option<String>,
    /// Имя итогового файла без расширения.
    pub file_stem: String,
    pub thumb_url: Option<String>,
}

/// Колбэк прогресса (потокобезопасный, клонируемый).
pub type ProgressFn = Arc<dyn Fn(DownloadProgress) + Send + Sync>;

/// Скачать один файл по URL с прогрессом.
pub async fn download_file(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    mut on_progress: impl FnMut(u64, Option<u64>) + Send,
) -> Result<u64> {
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let resp = client.get(url).send().await?;
    if resp.status().as_u16() == 429 {
        return Err(CoreError::RateLimited);
    }
    if !resp.status().is_success() {
        return Err(CoreError::Network(resp.error_for_status().unwrap_err()));
    }

    let total = resp.content_length();
    let mut file = tokio::fs::File::create(dest).await?;
    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;

    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        file.write_all(&chunk).await?;
        downloaded += chunk.len() as u64;
        on_progress(downloaded, total);
    }
    file.flush().await?;
    Ok(downloaded)
}

/// Полный сценарий загрузки медиа в папку `out_dir`.
///
/// * Если есть только `video_url` (progressive MP4) — скачиваем один файл.
/// * Если есть `video_url` + `audio_url` (DASH) — скачиваем параллельно и склеиваем FFmpeg.
/// * Опционально скачиваем превью.
pub async fn download_media(
    plan: &DownloadPlan,
    out_dir: &Path,
    cfg: &NetworkConfig,
    on_progress: ProgressFn,
) -> Result<PathBuf> {
    tokio::fs::create_dir_all(out_dir).await?;
    // Для медиа-файлов нужен запас по времени (крупные видео, медленный прокси).
    let mut dl_cfg = cfg.clone();
    if dl_cfg.timeout_secs < 600 {
        dl_cfg.timeout_secs = 600;
    }
    let client = build_client(&dl_cfg)?;
    let final_path = out_dir.join(format!("{}.mp4", plan.file_stem));

    // Общий потокобезопасный колбэк прогресса.
    let progress_arc: ProgressFn = on_progress;

    if let Some(audio_url) = &plan.audio_url {
        // --- DASH: video-only + audio-only параллельно ---
        let v_tmp = out_dir.join(format!("{}.video.tmp", plan.file_stem));
        let a_tmp = out_dir.join(format!("{}.audio.tmp", plan.file_stem));

        let p1 = progress_arc.clone();
        let p2 = progress_arc.clone();
        let c1 = client.clone();
        let c2 = client.clone();
        let v_url = plan.video_url.clone();
        let a_url = audio_url.clone();
        let v_path = v_tmp.clone();
        let a_path = a_tmp.clone();

        let video_task = tokio::spawn(async move {
            download_file(&c1, &v_url, &v_path, move |done, total| {
                let cb: &(dyn Fn(DownloadProgress) + Send + Sync) = &*p1;
                cb(DownloadProgress::from_bytes(done, total));
            })
            .await
        });
        let audio_task = tokio::spawn(async move {
            download_file(&c2, &a_url, &a_path, move |done, total| {
                let cb: &(dyn Fn(DownloadProgress) + Send + Sync) = &*p2;
                cb(DownloadProgress::from_bytes(done, total));
            })
            .await
        });

        let (v_res, a_res) = tokio::join!(video_task, audio_task);
        v_res.map_err(|e| CoreError::Other(format!("поток video: {e}")))??;
        a_res.map_err(|e| CoreError::Other(format!("поток audio: {e}")))??;

        // Склейка.
        let ffmpeg = ffmpeg::locate_ffmpeg().ok_or_else(|| {
            CoreError::Other("FFmpeg не найден. Положите ffmpeg рядом с приложением.".into())
        })?;
        ffmpeg::mux_video_audio(&ffmpeg, &v_tmp, &a_tmp, &final_path).await?;

        let _ = tokio::fs::remove_file(&v_tmp).await;
        let _ = tokio::fs::remove_file(&a_tmp).await;
    } else {
        // --- Progressive MP4 ---
        let p = progress_arc.clone();
        download_file(&client, &plan.video_url, &final_path, move |done, total| {
            let cb: &(dyn Fn(DownloadProgress) + Send + Sync) = &*p;
            cb(DownloadProgress::from_bytes(done, total));
        })
        .await?;
    }

    // Превью НЕ скачиваем: сохраняем только видео.
    let _ = &plan.thumb_url;

    Ok(final_path)
}
