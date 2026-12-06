//! Модуль парсинга публичных страниц Instagram (подход B).
//!
//! Извлекает прямые ссылки на медиа из публично доступных endpoint-ов,
//! используя заголовки мобильного браузера. Cookies не используются.

pub mod instagram;

pub use instagram::{
    embed_url, extract, page_url, shortcode_from_url, ParsedMedia,
};
