//! Сетевой слой: HTTP-клиент, ретраи, rate limiter, прокси, ротация User-Agent.
//!
//! Здесь сознательно НЕТ поддержки cookies: клиент не хранит и не отправляет их.
//! Это техническая гарантия работы «без авторизации».

pub mod client;
pub mod ratelimit;
pub mod retry;

pub use client::{build_client, NetworkConfig, DESKTOP_UA, MOBILE_UA};
pub use ratelimit::RateLimiter;
pub use retry::RetryPolicy;
