//! Retry с экспоненциальной задержкой и джиттером.

use crate::error::{CoreError, Result};
use std::future::Future;
use std::time::Duration;

/// Политика повторных попыток.
#[derive(Debug, Clone)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 4,
            base_delay_ms: 500,
            max_delay_ms: 15_000,
        }
    }
}

impl RetryPolicy {
    /// Задержка перед попыткой `attempt` (0-based): base * 2^n + jitter.
    pub fn backoff(&self, attempt: u32) -> Duration {
        use rand::Rng;
        let exp = self
            .base_delay_ms
            .saturating_mul(2u64.saturating_pow(attempt));
        let capped = exp.min(self.max_delay_ms);
        let jitter = if capped > 0 {
            rand::thread_rng().gen_range(0..=capped / 4)
        } else {
            0
        };
        Duration::from_millis(capped + jitter)
    }

    /// Определяет, стоит ли повторять запрос при данной ошибке.
    pub fn is_retryable(err: &CoreError) -> bool {
        match err {
            CoreError::RateLimited => true,
            CoreError::Network(e) => {
                e.is_timeout() || e.is_connect() || e.is_request() || e.status().map_or(false, |s| s.is_server_error())
            }
            _ => false,
        }
    }
}

/// Выполнить операцию с ретраями. `op` вызывается повторно при ретрайабельных ошибках.
pub async fn with_retry<F, Fut, T>(policy: &RetryPolicy, mut op: F) -> Result<T>
where
    F: FnMut(u32) -> Fut,
    Fut: Future<Output = Result<T>>,
{
    let mut last_err: Option<CoreError> = None;
    for attempt in 0..policy.max_attempts {
        match op(attempt).await {
            Ok(v) => return Ok(v),
            Err(e) => {
                if !RetryPolicy::is_retryable(&e) || attempt + 1 == policy.max_attempts {
                    return Err(e);
                }
                let delay = policy.backoff(attempt);
                tracing::warn!("попытка {} не удалась ({e}); повтор через {:?}", attempt + 1, delay);
                tokio::time::sleep(delay).await;
                last_err = Some(e);
            }
        }
    }
    Err(last_err.unwrap_or_else(|| CoreError::Other("исчерпаны попытки".into())))
}
