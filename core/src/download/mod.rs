//! Модуль загрузки: потоковая загрузка файлов с прогрессом и склейка через FFmpeg.

pub mod ffmpeg;
pub mod manager;

pub use ffmpeg::mux_video_audio;
pub use manager::{download_file, download_media, DownloadPlan};
