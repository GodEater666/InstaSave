//! Построение HTTP-клиента с заголовками мобильного браузера и опциональным прокси.

use reqwest::header::{
    HeaderMap, HeaderValue, ACCEPT, ACCEPT_LANGUAGE, REFERER, USER_AGENT,
};
use reqwest::Client;
use std::time::Duration;

/// User-Agent мобильного Safari — лучше всего подходит для публичных страниц/embed.
pub const MOBILE_UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) \
AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";

/// User-Agent десктопного Chrome — fallback.
pub const DESKTOP_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

/// Конфигурация сетевого слоя.
#[derive(Debug, Clone)]
pub struct NetworkConfig {
    /// Пользовательский прокси, например `http://127.0.0.1:8080` или `socks5://127.0.0.1:1080`.
    pub proxy: Option<String>,
    pub timeout_secs: u64,
    /// Ротация UA: несколько значений — выбирается случайно на запрос.
    pub user_agents: Vec<String>,
    /// Вежливая пауза между запросами (мс) — снижает риск 429.
    pub min_interval_ms: u64,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            proxy: None,
            timeout_secs: 30,
            user_agents: vec![MOBILE_UA.to_string(), DESKTOP_UA.to_string()],
            min_interval_ms: 500,
        }
    }
}

impl NetworkConfig {
    /// Случайный User-Agent из списка.
    pub fn pick_user_agent(&self) -> &str {
        use rand::seq::SliceRandom;
        self.user_agents
            .choose(&mut rand::thread_rng())
            .map(|s| s.as_str())
            .unwrap_or(MOBILE_UA)
    }
}

/// Собрать HTTP-клиент.
///
/// Cookies **не** включаются: `reqwest::cookie` не активирован в `Cargo.toml`,
/// и мы не добавляем cookie-заголовков вручную.
pub fn build_client(cfg: &NetworkConfig) -> reqwest::Result<Client> {
    let mut headers = HeaderMap::new();
    headers.insert(
        USER_AGENT,
        HeaderValue::from_str(cfg.pick_user_agent()).unwrap_or(HeaderValue::from_static(MOBILE_UA)),
    );
    headers.insert(
        ACCEPT,
        HeaderValue::from_static(
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        ),
    );
    headers.insert(ACCEPT_LANGUAGE, HeaderValue::from_static("en-US,en;q=0.9"));
    // Instagram ведёт себя стабильнее при наличии Referer.
    headers.insert(REFERER, HeaderValue::from_static("https://www.instagram.com/"));

    let mut builder = Client::builder()
        .default_headers(headers)
        .timeout(Duration::from_secs(cfg.timeout_secs))
        .connect_timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::limited(10))
        // Явно: без cookie store.
        .user_agent(cfg.pick_user_agent());

    if let Some(proxy_url) = &cfg.proxy {
        let proxy = reqwest::Proxy::all(normalize_proxy(proxy_url))?;
        builder = builder.proxy(proxy);
    }

    builder.build()
}

/// Приводит схему SOCKS-прокси к варианту с **удалённым** разрешением DNS
/// (`socks5h`/`socks4a`).
///
/// Это критично, когда локальный DNS подменён провайдером (отдаёт `127.0.0.1`)
/// или когда локальный резолвер выбирает недоступный через прокси IPv6-адрес.
/// При `socks5h` имя резолвит сам прокси, и проблемы локального DNS исчезают.
pub fn normalize_proxy(url: &str) -> String {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("socks5://") {
        format!("socks5h://{}", &url["socks5://".len()..])
    } else if lower.starts_with("socks4://") {
        format!("socks4a://{}", &url["socks4://".len()..])
    } else {
        url.to_string()
    }
}
