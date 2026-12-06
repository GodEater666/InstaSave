//! CLI InstaSave — Windows-утилита и инструмент отладки парсера.
//!
//! Примеры:
//! ```text
//! instasave-cli <url> --out <dir>
//! instasave-cli <url> --info
//! instasave-cli <url> --out <dir> --proxy socks5://127.0.0.1:1080
//! ```

use instasave_core::download_to;
use instasave_core::error::exit_code;
use instasave_core::network::NetworkConfig;
use instasave_core::{resolve, DownloadProgress};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

struct Args {
    url: String,
    out: Option<PathBuf>,
    info_only: bool,
    proxy: Option<String>,
}

fn parse_args() -> Result<Args, String> {
    let mut url: Option<String> = None;
    let mut out: Option<PathBuf> = None;
    let mut info_only = false;
    let mut proxy: Option<String> = None;

    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--out" | "-o" => {
                out = Some(PathBuf::from(
                    it.next().ok_or("после --out нужен путь")?,
                ));
            }
            "--info" | "-i" => info_only = true,
            "--proxy" => {
                proxy = Some(it.next().ok_or("после --proxy нужен URL")?);
            }
            "--help" | "-h" => return Err("help".into()),
            other if other.starts_with('-') => {
                return Err(format!("неизвестный флаг: {other}"));
            }
            other => {
                if url.is_none() {
                    url = Some(other.to_string());
                } else {
                    return Err("указано более одной ссылки".into());
                }
            }
        }
    }

    Ok(Args {
        url: url.ok_or("не указана ссылка на публикацию Instagram")?,
        out,
        info_only,
        proxy,
    })
}

fn print_help() {
    println!(
        "InstaSave CLI — скачивание публичных видео Instagram без авторизации и cookies.\n\n\
         ИСПОЛЬЗОВАНИЕ:\n  \
         instasave-cli <URL> [--out <ПАПКА>] [--info] [--proxy <URL>]\n\n\
         АРГУМЕНТЫ:\n  \
         <URL>            Ссылка на Reels / пост / IGTV\n  \
         --out, -o        Папка сохранения\n  \
         --info, -i       Только показать извлечённые данные (без скачивания)\n  \
         --proxy          HTTP/SOCKS5 прокси, напр. socks5://127.0.0.1:1080\n  \
         --help, -h       Эта справка\n\n\
         Приложение работает БЕЗ авторизации и не использует cookies.\n"
    );
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) if e == "help" => {
            print_help();
            return ExitCode::from(exit_code::OK as u8);
        }
        Err(e) => {
            eprintln!("Ошибка аргументов: {e}");
            print_help();
            return ExitCode::from(exit_code::GENERIC as u8);
        }
    };

    let cfg = NetworkConfig {
        proxy: args.proxy.clone(),
        ..Default::default()
    };

    // 1) Только показать извлечённые данные (без скачивания).
    if args.info_only {
        let info = match resolve(&args.url, &cfg).await {
            Ok(i) => i,
            Err(e) => {
                eprintln!("{}", e.user_message());
                return ExitCode::from(e.exit_code() as u8);
            }
        };
        match serde_json::to_string_pretty(&info) {
            Ok(s) => println!("{s}"),
            Err(_) => println!("{info:?}"),
        }
        return ExitCode::from(exit_code::OK as u8);
    }

    let out_dir = args.out.clone().unwrap_or_else(|| PathBuf::from("."));
    println!("Сохранение в: {}", out_dir.display());

    // 2) Загрузка с прогрессом. Единый путь: yt-dlp (с прокси) → fallback reqwest.
    let last_bucket = AtomicU8::new(255);
    let on_progress = Arc::new(move |p: DownloadProgress| {
        let bucket = p.percent.floor() as u8;
        if bucket != last_bucket.load(Ordering::Relaxed) {
            last_bucket.store(bucket, Ordering::Relaxed);
            print!("\rЗагрузка: {:>5.1}%", p.percent);
            use std::io::Write;
            let _ = std::io::stdout().flush();
        }
    });

    match download_to(&args.url, &out_dir, &cfg, on_progress).await {
        Ok(path) => {
            println!("\nГотово: {}", path.display());
            ExitCode::from(exit_code::OK as u8)
        }
        Err(e) => {
            eprintln!("\n{}", e.user_message());
            ExitCode::from(e.exit_code() as u8)
        }
    }
}
