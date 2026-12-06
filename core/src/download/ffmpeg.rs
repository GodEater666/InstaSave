//! Обёртка FFmpeg: поиск бинарника и склейка раздельных video/audio потоков.

use crate::error::{CoreError, Result};
use std::path::{Path, PathBuf};
use tokio::process::Command;

/// Флаг Windows: не создавать консольное окно для дочернего процесса.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Найти `ffmpeg`:
/// 1. env `FFMPEG_PATH`
/// 2. рядом с исполняемым файлом
/// 3. в PATH
pub fn locate_ffmpeg() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("FFMPEG_PATH") {
        let path = PathBuf::from(p);
        if path.exists() {
            return Some(path);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }

    which("ffmpeg")
}

fn which(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.exists() {
            return Some(candidate);
        }
        if cfg!(windows) {
            let exe = dir.join(format!("{name}.exe"));
            if exe.exists() {
                return Some(exe);
            }
        }
    }
    None
}

/// Склеить video-only и audio-only потоки в итоговый MP4 (copy, без перекодирования).
pub async fn mux_video_audio(
    ffmpeg: &Path,
    video: &Path,
    audio: &Path,
    out: &Path,
) -> Result<()> {
    let mut cmd = Command::new(ffmpeg);
    cmd.arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(video)
        .arg("-i")
        .arg(audio)
        .args(["-c", "copy", "-map", "0:v:0", "-map", "1:a:0"])
        .arg("-movflags")
        .arg("+faststart")
        .arg(out);

    // Не показывать всплывающее консольное окно ffmpeg в Windows.
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let status = cmd.status().await?;

    if !status.success() {
        return Err(CoreError::Process(format!(
            "FFmpeg завершился с кодом {:?}",
            status.code()
        )));
    }
    Ok(())
}
