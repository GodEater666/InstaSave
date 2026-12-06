//! Обёртка вызова `yt-dlp` **без cookies**.
//!
//! Принципиально: мы **никогда** не передаём `--cookies` или `--cookies-from-browser`,
//! а также используем `--ignore-config`, чтобы пользовательский конфиг yt-dlp
//! (в котором могут быть настройки cookies) не подхватился. Так гарантируется
//! работа без авторизации.

use crate::error::{CoreError, Result};
use crate::models::{MediaInfo, MediaKind};
use crate::network::client::normalize_proxy;
use crate::parser::instagram::shortcode_from_url;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

/// Флаг Windows: не создавать консольное окно для дочернего процесса.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Обёртка над бинарником yt-dlp.
#[derive(Debug, Clone)]
pub struct YtDlp {
    pub binary: PathBuf,
}

impl YtDlp {
    pub fn new(binary: impl Into<PathBuf>) -> Self {
        Self {
            binary: binary.into(),
        }
    }

    /// Найти yt-dlp: env `INSTASAVE_YTDLP` → рядом с exe → PATH.
    pub fn locate() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("INSTASAVE_YTDLP") {
            let path = PathBuf::from(p);
            if path.exists() {
                return Some(path);
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let name = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
                let candidate = dir.join(name);
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
        let name = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
        std::env::var_os("PATH").and_then(|path_var| {
            std::env::split_paths(&path_var).find_map(|dir| {
                let c = dir.join(name);
                if c.exists() {
                    Some(c)
                } else {
                    None
                }
            })
        })
    }

    /// Добавить `--proxy`, если прокси задан (пустая строка игнорируется).
    ///
    /// Схема SOCKS нормализуется к варианту с удалённым разрешением DNS
    /// (`socks5h`), чтобы имя резолвил сам прокси.
    fn apply_proxy(cmd: &mut Command, proxy: Option<&str>) {
        if let Some(p) = proxy {
            let p = p.trim();
            if !p.is_empty() {
                cmd.arg("--proxy").arg(normalize_proxy(p));
            }
        }
    }

    /// Базовые флаги, исключающие cookies и лишний шум.
    fn base_args() -> Vec<&'static str> {
        vec![
            "--ignore-config", // не читать конфиг (там могли быть cookies)
            "--no-warnings",
            "--no-playlist",
            "--no-cache-dir",
            "--no-continue",
            // ВАЖНО: НЕ добавляем --cookies / --cookies-from-browser.
        ]
    }

    /// Получить метаданные (без скачивания) через `--dump-single-json`.
    ///
    /// Ошибка «login required» преобразуется в [`CoreError::LoginWall`].
    pub async fn probe(&self, url: &str, proxy: Option<&str>) -> Result<MediaInfo> {
        let mut cmd = Command::new(&self.binary);
        for a in Self::base_args() {
            cmd.arg(a);
        }
        cmd.args(["--dump-single-json", "--skip-download"]).arg(url);
        Self::apply_proxy(&mut cmd, proxy);

        // Не показывать всплывающее консольное окно yt-dlp в Windows.
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let output = cmd.output().await.map_err(|e| {
            CoreError::Process(format!("не удалось запустить yt-dlp: {e}"))
        })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            return Err(map_ytdlp_error(&stderr));
        }

        let json: Value = serde_json::from_slice(&output.stdout)
            .map_err(|e| CoreError::Parse(format!("некорректный JSON от yt-dlp: {e}")))?;

        Ok(media_from_json(url, &json))
    }

    /// Скачать медиа через yt-dlp, стримя строки прогресса в `on_line`.
    ///
    /// Возвращает путь к итоговому файлу (best-effort: по имени из `--print`).
    pub async fn download(
        &self,
        url: &str,
        out_dir: &Path,
        file_stem: &str,
        proxy: Option<&str>,
        mut on_line: impl FnMut(&str) + Send,
    ) -> Result<PathBuf> {
        tokio::fs::create_dir_all(out_dir).await?;
        let template = out_dir.join(format!("{file_stem}.%(ext)s"));

        let mut cmd = Command::new(&self.binary);
        for a in Self::base_args() {
            cmd.arg(a);
        }
        cmd.args([
            "--newline",
            "--no-part",
            "--merge-output-format",
            "mp4",
            "-f",
            "bv*+ba/b[ext=mp4]/b",
            "--print",
            "after_move:filepath",
            "-o",
        ])
        .arg(&template)
        .arg(url);
        Self::apply_proxy(&mut cmd, proxy);

        // Не показывать всплывающее консольное окно yt-dlp в Windows.
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| CoreError::Process(format!("не удалось запустить yt-dlp: {e}")))?;

        let stdout = child.stdout.take().expect("stdout piped");
        let stderr = child.stderr.take().expect("stderr piped");
        let mut reader = BufReader::new(stdout).lines();
        let mut err_reader = BufReader::new(stderr).lines();

        let mut final_path: Option<PathBuf> = None;
        let mut stderr_buf = String::new();

        // Читаем stdout (прогресс + путь) и stderr параллельно.
        let stderr_task = tokio::spawn(async move {
            let mut buf = String::new();
            while let Ok(Some(line)) = err_reader.next_line().await {
                buf.push_str(&line);
                buf.push('\n');
            }
            buf
        });

        while let Ok(Some(line)) = reader.next_line().await {
            if line.contains(std::path::MAIN_SEPARATOR) || line.ends_with(".mp4") {
                final_path = Some(PathBuf::from(line.trim()));
            }
            on_line(&line);
        }

        let status = child
            .wait()
            .await
            .map_err(|e| CoreError::Process(format!("yt-dlp: {e}")))?;

        if let Ok(err) = stderr_task.await {
            stderr_buf = err;
        }

        if !status.success() {
            return Err(map_ytdlp_error(&stderr_buf));
        }

        final_path.ok_or_else(|| {
            CoreError::Other("yt-dlp завершился успешно, но путь к файлу не получен".into())
        })
    }
}

/// Преобразовать ошибку yt-dlp в доменную.
fn map_ytdlp_error(stderr: &str) -> CoreError {
    let lower = stderr.to_lowercase();
    if lower.contains("login required")
        || lower.contains("requested content is not available")
        || lower.contains("use --cookies")
        || lower.contains("rate-limit reached")
    {
        if lower.contains("rate-limit") || lower.contains("429") {
            return CoreError::RateLimited;
        }
        if lower.contains("login") || lower.contains("cookies") {
            return CoreError::LoginWall;
        }
    }
    if lower.contains("unsupported url") || lower.contains("not a valid url") {
        return CoreError::BadUrl;
    }
    if lower.contains("video unavailable") || lower.contains("404") {
        return CoreError::MediaNotFound;
    }
    CoreError::Process(stderr.trim().to_string())
}

/// Разобрать строку прогресса yt-dlp вида:
/// `[download]  45.3% of  10.00MiB at  1.20MiB/s ETA 00:05`
///
/// Возвращает [`crate::models::DownloadProgress`] с процентом и общим размером
/// (если они распознаны).
pub fn parse_progress_line(line: &str) -> Option<crate::models::DownloadProgress> {
    use crate::models::DownloadProgress;
    use regex::Regex;
    use std::sync::OnceLock;

    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(
            r"(?i)\[download\]\s+([0-9]+(?:\.[0-9]+)?)%\s+of\s+~?\s*([0-9]+(?:\.[0-9]+)?)\s*([KMGT]?i?B)",
        )
        .expect("валидная регулярка прогресса")
    });

    let caps = re.captures(line)?;
    let percent: f64 = caps.get(1)?.as_str().parse().ok()?;
    let size: f64 = caps.get(2)?.as_str().parse().ok()?;
    let unit = caps.get(3)?.as_str().to_ascii_uppercase();

    let mult: f64 = match unit.as_str() {
        "B" => 1.0,
        "KIB" => 1024.0,
        "MIB" => 1024.0 * 1024.0,
        "GIB" => 1024.0 * 1024.0 * 1024.0,
        "TIB" => 1024.0f64.powi(4),
        "KB" => 1000.0,
        "MB" => 1_000_000.0,
        "GB" => 1_000_000_000.0,
        "TB" => 1_000_000_000_000.0,
        _ => return None,
    };

    let total = (size * mult).round() as u64;
    if total == 0 {
        return None;
    }
    let downloaded = ((percent / 100.0) * total as f64).round() as u64;
    Some(DownloadProgress {
        downloaded_bytes: downloaded,
        total_bytes: Some(total),
        percent,
        speed_bps: None,
        eta_secs: None,
    })
}

/// Построить [`MediaInfo`] из JSON-ответа yt-dlp.
fn media_from_json(original_url: &str, json: &Value) -> MediaInfo {
    let (shortcode, kind) = shortcode_from_url(original_url)
        .map(|(c, k)| (c, k))
        .unwrap_or_else(|| {
            (
                json.get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("media")
                    .to_string(),
                MediaKind::Unknown,
            )
        });

    let thumbnail = json
        .get("thumbnail")
        .and_then(|v| v.as_str())
        .map(String::from);
    let width = json.get("width").and_then(|v| v.as_u64()).map(|v| v as u32);
    let height = json.get("height").and_then(|v| v.as_u64()).map(|v| v as u32);

    let (video_url, audio_url) = pick_streams(json);

    MediaInfo {
        shortcode,
        kind,
        video_url: video_url.clone(),
        audio_url,
        thumbnail_url: thumbnail,
        width,
        height,
        is_video: video_url.is_some(),
        source: "yt-dlp".to_string(),
        requires_login: false,
    }
}

/// Выбрать лучший video-only и audio-only поток из `formats`.
fn pick_streams(json: &Value) -> (Option<String>, Option<String>) {
    // Одиночный формат: есть прямой url.
    if let Some(u) = json.get("url").and_then(|v| v.as_str()) {
        return (Some(u.to_string()), None);
    }

    let formats = match json.get("formats").and_then(|v| v.as_array()) {
        Some(f) => f,
        None => return (None, None),
    };

    let mut best_video: Option<(u32, String)> = None;
    let mut best_audio: Option<(u32, String)> = None;

    for f in formats {
        let url = match f.get("url").and_then(|v| v.as_str()) {
            Some(u) => u.to_string(),
            None => continue,
        };
        let vcodec = f.get("vcodec").and_then(|v| v.as_str()).unwrap_or("none");
        let acodec = f.get("acodec").and_then(|v| v.as_str()).unwrap_or("none");
        let h = f.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let abr = f.get("abr").and_then(|v| v.as_u64()).unwrap_or(0) as u32;

        if vcodec != "none" && acodec == "none" {
            // video-only (DASH)
            if best_video.as_ref().map_or(true, |(bh, _)| h > *bh) {
                best_video = Some((h, url));
            }
        } else if vcodec == "none" && acodec != "none" {
            // audio-only
            if best_audio.as_ref().map_or(true, |(ba, _)| abr > *ba) {
                best_audio = Some((abr, url));
            }
        } else if vcodec != "none" && acodec != "none" {
            // progressive — используем как video-поток, если нет лучшего
            if best_video.as_ref().map_or(true, |(bh, _)| h > *bh) {
                best_video = Some((h, url));
            }
        }
    }

    (
        best_video.map(|(_, u)| u),
        best_audio.map(|(_, u)| u),
    )
}
