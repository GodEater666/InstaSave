//! Простой асинхронный rate limiter (минимальный интервал между запросами).

use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

/// Ограничитель частоты: гарантирует, что между вызовами [`RateLimiter::wait`]
/// проходит не меньше `min_interval`.
#[derive(Clone)]
pub struct RateLimiter {
    inner: Arc<Mutex<Instant>>,
    min_interval: Duration,
}

impl RateLimiter {
    pub fn new(min_interval_ms: u64) -> Self {
        Self {
            // "последний вызов" в прошлом, чтобы первый запрос не ждал.
            inner: Arc::new(Mutex::new(
                Instant::now() - Duration::from_millis(min_interval_ms),
            )),
            min_interval: Duration::from_millis(min_interval_ms),
        }
    }

    /// Подождать, если нужно, чтобы соблюсти интервал.
    pub async fn wait(&self) {
        let mut last = self.inner.lock().await;
        let elapsed = last.elapsed();
        if elapsed < self.min_interval {
            tokio::time::sleep(self.min_interval - elapsed).await;
        }
        *last = Instant::now();
    }
}
