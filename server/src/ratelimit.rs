//! Limitador de taxa por conexão (token bucket) para anti-cheat/anti-spam.

use std::time::Instant;

pub struct RateLimiter {
    capacity: f64,
    tokens: f64,
    refill_per_sec: f64,
    last: Instant,
}

impl RateLimiter {
    pub fn new(capacity: f64, refill_per_sec: f64) -> Self {
        Self {
            capacity,
            tokens: capacity,
            refill_per_sec,
            last: Instant::now(),
        }
    }

    pub fn allow(&mut self) -> bool {
        self.allow_at(Instant::now())
    }

    pub fn allow_at(&mut self, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.last).as_secs_f64();
        self.last = now;
        self.tokens = (self.tokens + elapsed * self.refill_per_sec).min(self.capacity);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn rate_limiter_bloqueia_excesso_e_recarrega() {
        let start = Instant::now();
        let mut rl = RateLimiter::new(3.0, 2.0);
        rl.last = start;

        assert!(rl.allow_at(start));
        assert!(rl.allow_at(start));
        assert!(rl.allow_at(start));
        assert!(!rl.allow_at(start)); // 4ª no mesmo instante é bloqueada

        // Após 1 segundo, recarrega 2 tokens.
        let t1 = start + Duration::from_secs(1);
        assert!(rl.allow_at(t1));
        assert!(rl.allow_at(t1));
        assert!(!rl.allow_at(t1));
    }
}
