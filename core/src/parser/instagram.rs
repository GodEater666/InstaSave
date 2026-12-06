//! Прямой парсер публичных страниц Instagram без авторизации и cookies.
//!
//! Стратегия извлечения (по убыванию надёжности без входа):
//! 1. `embed/captioned/` — HTML со встроенным JSON (`video_url`, `video_versions[]`).
//! 2. Основная страница — `<meta property="og:video">`.
//! 3. Сканирование «сырого» JSON в HTML на поле `video_url`.
//!
//! Если все endpoint-ы возвращают login-wall — возвращаем [`CoreError::LoginWall`],
//! чтобы приложение честно сообщило пользователю о невозможности скачать без входа.

use crate::error::{CoreError, Result};
use crate::models::{MediaInfo, MediaKind};
use crate::network::{build_client, NetworkConfig, RateLimiter, RetryPolicy};
use regex::Regex;
use std::sync::OnceLock;

/// Нормализованный результат разбора одной страницы.
#[derive(Debug, Clone, Default)]
pub struct ParsedMedia {
    pub video_url: Option<String>,
    pub audio_url: Option<String>,
    pub thumbnail_url: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub is_video: bool,
}

/// Извлечь shortcode и тип публикации из ссылки Instagram.
///
/// Поддерживаемые формы:
/// * `https://www.instagram.com/reel/{code}/`
/// * `https://www.instagram.com/reels/{code}/`
/// * `https://www.instagram.com/p/{code}/`
/// * `https://www.instagram.com/tv/{code}/`
/// * без схемы, с query-параметрами и т.п.
pub fn shortcode_from_url(input: &str) -> Option<(String, MediaKind)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(
            r"(?i)instagram\.com/(?:reels?|p|tv)/(?P<code>[A-Za-z0-9_-]{5,})",
        )
        .expect("валидная регулярка")
    });

    let caps = re.captures(input.trim())?;
    let code = caps.name("code")?.as_str().to_string();

    let lower = input.to_lowercase();
    let kind = if lower.contains("/reel/") || lower.contains("/reels/") {
        MediaKind::Reel
    } else if lower.contains("/tv/") {
        MediaKind::Igtv
    } else if lower.contains("/p/") {
        MediaKind::Post
    } else {
        MediaKind::Unknown
    };

    Some((code, kind))
}

fn kind_path(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Reel => "reel",
        MediaKind::Igtv => "tv",
        MediaKind::Post | MediaKind::Unknown => "p",
    }
}

/// URL embed-страницы (наиболее стабильна без входа).
pub fn embed_url(shortcode: &str, kind: MediaKind) -> String {
    format!(
        "https://www.instagram.com/{}/{}/embed/captioned/",
        kind_path(kind),
        shortcode
    )
}

/// URL обычной страницы (для OG-тегов).
pub fn page_url(shortcode: &str, kind: MediaKind) -> String {
    format!(
        "https://www.instagram.com/{}/{}/",
        kind_path(kind),
        shortcode
    )
}

/// Главная функция: попытаться получить медиа всеми способами без cookies.
pub async fn extract(url: &str, cfg: &NetworkConfig) -> Result<MediaInfo> {
    let (shortcode, kind) = shortcode_from_url(url).ok_or(CoreError::BadUrl)?;
    let client = build_client(cfg)?;
    let limiter = RateLimiter::new(cfg.min_interval_ms);
    let policy = RetryPolicy::default();

    // 1) embed
    if let Some(info) = try_endpoint(
        client.clone(),
        &limiter,
        &policy,
        &embed_url(&shortcode, kind),
        &shortcode,
        kind,
        "embed",
    )
    .await?
    {
        return Ok(info);
    }

    // 2) основная страница (OG)
    if let Some(info) = try_endpoint(
        client.clone(),
        &limiter,
        &policy,
        &page_url(&shortcode, kind),
        &shortcode,
        kind,
        "og",
    )
    .await?
    {
        return Ok(info);
    }

    // Везде пусто или login-wall — честно сообщаем.
    Err(CoreError::LoginWall)
}

/// Запросить endpoint и распарсить. Возвращает `Ok(None)`, если медиа не найдено
/// (чтобы перейти к следующему способу), и `Err` при фатальных ошибках.
async fn try_endpoint(
    client: reqwest::Client,
    limiter: &RateLimiter,
    policy: &RetryPolicy,
    endpoint: &str,
    shortcode: &str,
    kind: MediaKind,
    source: &str,
) -> Result<Option<MediaInfo>> {
    limiter.wait().await;

    let url = endpoint.to_string();
    // `move`-замыкание захватывает владение client/url, поэтому возвращаемый
    // future не заимствует переменные — это корректно для `FnMut -> Future`.
    let html = crate::network::retry::with_retry(policy, move |_attempt| {
        let client = client.clone();
        let url = url.clone();
        async move { fetch_html(&client, &url).await }
    })
    .await?;

    let parsed = parse_html(&html);

    if parsed.is_video || parsed.video_url.is_some() {
        return Ok(Some(MediaInfo {
            shortcode: shortcode.to_string(),
            kind,
            video_url: parsed.video_url,
            audio_url: parsed.audio_url,
            thumbnail_url: parsed.thumbnail_url,
            width: parsed.width,
            height: parsed.height,
            is_video: parsed.is_video,
            source: source.to_string(),
            requires_login: false,
        }));
    }

    // Нашли хотя бы превью (пост-фото) — тоже полезный результат.
    if parsed.thumbnail_url.is_some() {
        return Ok(Some(MediaInfo {
            shortcode: shortcode.to_string(),
            kind,
            video_url: None,
            audio_url: None,
            thumbnail_url: parsed.thumbnail_url,
            width: parsed.width,
            height: parsed.height,
            is_video: false,
            source: source.to_string(),
            requires_login: false,
        }));
    }

    Ok(None)
}

/// HTTP GET с обработкой статусов (429 → RateLimited, 404 → MediaNotFound).
async fn fetch_html(client: &reqwest::Client, url: &str) -> Result<String> {
    let resp = client.get(url).send().await?;
    let status = resp.status();

    if status.as_u16() == 429 {
        return Err(CoreError::RateLimited);
    }
    if status.as_u16() == 404 {
        return Err(CoreError::MediaNotFound);
    }
    if status.is_server_error() {
        return Err(CoreError::Network(
            resp.error_for_status().unwrap_err(),
        ));
    }

    Ok(resp.text().await?)
}

/// Разобрать HTML: OG-теги, встроенный JSON, массивы `video_versions`.
pub fn parse_html(html: &str) -> ParsedMedia {
    let mut out = ParsedMedia::default();

    // 1) OG-теги (могут быть в HTML-escaped виде).
    out.thumbnail_url = out
        .thumbnail_url
        .or_else(|| og_meta(html, "og:image"))
        .or_else(|| og_meta(html, "og:image:secure_url"));
    out.video_url = out.video_url.or_else(|| og_meta(html, "og:video"));
    out.width = out.width.or_else(|| og_meta(html, "og:video:width").and_then(|v| v.parse().ok()));
    out.height = out.height.or_else(|| og_meta(html, "og:video:height").and_then(|v| v.parse().ok()));

    // 2) Встроенный JSON: `"video_url":"..."`.
    if out.video_url.is_none() {
        out.video_url = extract_json_string(html, "video_url");
    }
    if out.thumbnail_url.is_none() {
        out.thumbnail_url = extract_json_string(html, "display_url");
    }

    // 3) `video_versions:[{...,"url":"..."}]` — массив с несколькими качествами.
    if out.video_url.is_none() {
        if let Some((url, w, h)) = first_video_version(html) {
            out.video_url = Some(url);
            out.width = out.width.or(w);
            out.height = out.height.or(h);
        }
    }

    out.is_video = out.video_url.is_some();
    out
}

/// Достать `<meta property="{prop}" content="...">`.
fn og_meta(html: &str, prop: &str) -> Option<String> {
    // Ищем в обоих порядках атрибутов.
    let patterns = [
        format!(r#"(?is)<meta[^>]+property=["']{prop}["'][^>]+content=["']([^"']+)["']"#),
        format!(r#"(?is)<meta[^>]+content=["']([^"']+)["'][^>]+property=["']{prop}["']"#),
    ];
    for p in patterns {
        if let Ok(re) = Regex::new(&p) {
            if let Some(c) = re.captures(html) {
                if let Some(m) = c.get(1) {
                    return Some(html_unescape(m.as_str()));
                }
            }
        }
    }
    None
}

/// Найти `"key":"value"` в тексте и вернуть раскодированное значение.
fn extract_json_string(html: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":\"");
    let start = html.find(&needle)? + needle.len();
    let rest = &html[start..];
    let mut end = 0usize;
    let bytes = rest.as_bytes();
    while end < bytes.len() {
        if bytes[end] == b'"' && (end == 0 || bytes[end - 1] != b'\\') {
            break;
        }
        end += 1;
    }
    let raw = &rest[..end];
    let value = json_unescape(raw);
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

/// Найти `"video_versions":[ ... ]`, распарсить и вернуть первый url + размеры.
fn first_video_version(html: &str) -> Option<(String, Option<u32>, Option<u32>)> {
    let key = "\"video_versions\":";
    let kpos = html.find(key)?;
    let after = &html[kpos + key.len()..];
    let arr = extract_json_array(after)?;
    let value: serde_json::Value = serde_json::from_str(&arr).ok()?;
    let first = value.as_array()?.first()?;
    let url = first.get("url")?.as_str()?.to_string();
    let w = first.get("width").and_then(|v| v.as_u64()).map(|v| v as u32);
    let h = first.get("height").and_then(|v| v.as_u64()).map(|v| v as u32);
    Some((json_unescape(&url), w, h))
}

/// Извлечь сбалансированный JSON-массив, начиная с первого `[`.
fn extract_json_array(s: &str) -> Option<String> {
    let start = s.find('[')?;
    let bytes = s.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escaped = false;
    let mut i = start;
    while i < bytes.len() {
        let c = bytes[i];
        if in_str {
            if escaped {
                escaped = false;
            } else if c == b'\\' {
                escaped = true;
            } else if c == b'"' {
                in_str = false;
            }
        } else {
            match c {
                b'"' => in_str = true,
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(s[start..=i].to_string());
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

/// HTML-unescape (`&` и т.п.).
fn html_unescape(s: &str) -> String {
    s.replace("\u{26}amp;", "\u{26}")
        .replace("\u{26}quot;", "\"")
        .replace("\u{26}#039;", "'")
        .replace("\u{26}apos;", "'")
        .replace("\u{26}lt;", "<")
        .replace("\u{26}gt;", ">")
}

/// Раскодировать JSON-escape (`\uXXXX`, `\/`, `\"` и т.д.).
fn json_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('u') => {
                let hex: String = (0..4).filter_map(|_| chars.next()).collect();
                if hex.len() == 4 {
                    if let Ok(code) = u16::from_str_radix(&hex, 16) {
                        // Обработка сурогатных пар.
                        if (0xD800..=0xDBFF).contains(&code) {
                            let mut clone = chars.clone();
                            if clone.next() == Some('\\') && clone.next() == Some('u') {
                                let low_hex: String =
                                    (0..4).filter_map(|_| clone.next()).collect();
                                if let Ok(low) = u16::from_str_radix(&low_hex, 16) {
                                    if (0xDC00..=0xDFFF).contains(&low) {
                                        let combined = 0x10000
                                            + ((code as u32 - 0xD800) << 10)
                                            + (low as u32 - 0xDC00);
                                        out.push(char::from_u32(combined).unwrap_or('\u{fffd}'));
                                        chars = clone;
                                        continue;
                                    }
                                }
                            }
                        }
                        out.push(char::from_u32(code as u32).unwrap_or('\u{fffd}'));
                    }
                }
            }
            Some('/') => out.push('/'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some(other) => out.push(other),
            None => break,
        }
    }
    out
}

/// Эвристика: страница является login-wall (требует вход).
pub fn looks_like_login_wall(html: &str) -> bool {
    let lower = html.to_lowercase();
    if lower.contains("/accounts/login") || lower.contains("\"require_login\":true") {
        return true;
    }
    // Заглушка без медиа и с упоминанием входа.
    let has_media = lower.contains("video_url") || lower.contains("og:video");
    !has_media && lower.contains("log in") && html.len() < 60_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_reel_url() {
        let (code, kind) =
            shortcode_from_url("https://www.instagram.com/reel/ABC123xyz/?utm=1").unwrap();
        assert_eq!(code, "ABC123xyz");
        assert_eq!(kind, MediaKind::Reel);
    }

    #[test]
    fn parses_post_url() {
        let (code, kind) = shortcode_from_url("https://instagram.com/p/XYZ789/").unwrap();
        assert_eq!(code, "XYZ789");
        assert_eq!(kind, MediaKind::Post);
    }

    #[test]
    fn rejects_bad_url() {
        assert!(shortcode_from_url("https://example.com/foo").is_none());
    }

    #[test]
    fn extracts_video_url_from_json() {
        let html = r#"<script>var x={"video_url":"https:\/\/scontent.cdninstagram.com\/v\/t1.mp4?x=1\u0026y=2"}</script>"#;
        let parsed = parse_html(html);
        assert!(parsed.is_video);
        assert_eq!(
            parsed.video_url.unwrap(),
            "https://scontent.cdninstagram.com/v/t1.mp4?x=1&y=2"
        );
    }

    #[test]
    fn extracts_og_video() {
        let html = r#"<meta property="og:video" content="https://cdn.example.com/a.mp4" />"#;
        let parsed = parse_html(html);
        assert_eq!(
            parsed.video_url.unwrap(),
            "https://cdn.example.com/a.mp4"
        );
    }

    #[test]
    fn extracts_video_versions() {
        let html = r#"<script>{"video_versions":[{"width":1080,"height":1920,"url":"https:\/\/cdn\/v.mp4"}]}</script>"#;
        let parsed = parse_html(html);
        assert_eq!(parsed.width, Some(1080));
        assert_eq!(parsed.height, Some(1920));
        assert_eq!(parsed.video_url.unwrap(), "https://cdn/v.mp4");
    }

    #[test]
    fn detects_login_wall() {
        let html = r#"<a href="/accounts/login/">Log in</a>"#;
        assert!(looks_like_login_wall(html));
    }
}
