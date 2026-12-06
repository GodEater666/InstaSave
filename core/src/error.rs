//! Единый тип ошибок ядра.
//!
//! Важно: варианты ошибок сопоставлены понятным пользователю сообщениям
//! (см. [`CoreError::user_message`]). Приложение показывает их в UI как есть.

use std::error::Error as StdError;
use thiserror::Error;

/// Коды выхода CLI (используются в `instasave-cli`).
pub mod exit_code {
    pub const OK: i32 = 0;
    pub const GENERIC: i32 = 1;
    /// Требуется авторизация (login-wall) — скачать без входа нельзя.
    pub const LOGIN_REQUIRED: i32 = 2;
    /// Не удалось распознать ссылку.
    pub const BAD_URL: i32 = 3;
    /// Медиа не найдено (удалено / только фото).
    pub const NOT_FOUND: i32 = 4;
    /// Сеть / 429.
    pub const NETWORK: i32 = 5;
}

#[derive(Debug, Error)]
pub enum CoreError {
    /// Instagram вернул login-wall: контент не является публично доступным.
    #[error("Этот контент требует входа. Приложение работает без авторизации и не может скачать данный материал.")]
    LoginWall,

    #[error("Instagram временно ограничил запросы (429). Подождите немного и повторите.")]
    RateLimited,

    #[error("Не удалось распознать ссылку. Вставьте ссылку на Reels, пост или IGTV.")]
    BadUrl,

    #[error("Видео не найдено. Возможно, публикация удалена или содержит только фото.")]
    MediaNotFound,

    #[error("Не удалось подключиться. Проверьте интернет/прокси. Детали: {0}")]
    Network(#[from] reqwest::Error),

    #[error("Ошибка разбора страницы: {0}")]
    Parse(String),

    #[error("Ошибка ввода/вывода: {0}")]
    Io(#[from] std::io::Error),

    #[error("Внешний процесс завершился с ошибкой: {0}")]
    Process(String),

    #[error("{0}")]
    Other(String),
}

impl CoreError {
    /// Понятное пользователю сообщение для отображения в UI.
    ///
    /// Для сетевых ошибок добавляет первопричину из цепочки `source`
    /// (reqwest прячет DNS/connection-детали в источнике, а не в верхнем тексте).
    pub fn user_message(&self) -> String {
        let mut msg = self.to_string();
        if let CoreError::Network(err) = self {
            let mut src: Option<&(dyn std::error::Error + 'static)> = err.source();
            while let Some(cause) = src {
                msg.push_str(" → ");
                msg.push_str(&cause.to_string());
                src = cause.source();
            }
        }
        msg
    }

    /// Код выхода CLI, соответствующий ошибке.
    pub fn exit_code(&self) -> i32 {
        use exit_code::*;
        match self {
            CoreError::LoginWall => LOGIN_REQUIRED,
            CoreError::BadUrl => BAD_URL,
            CoreError::MediaNotFound => NOT_FOUND,
            CoreError::RateLimited | CoreError::Network(_) => NETWORK,
            _ => GENERIC,
        }
    }
}

pub type Result<T> = std::result::Result<T, CoreError>;
