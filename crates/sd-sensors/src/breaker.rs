//! Circuit breaker for a flaky provider.
//!
//! Three failures in a row open the breaker for 5 s; each further failure
//! after it closes again doubles the pause, up to 5 minutes. One success
//! resets everything.

use std::time::{Duration, Instant};

pub const FAILURES_TO_OPEN: u32 = 3;
pub const FIRST_PAUSE: Duration = Duration::from_secs(5);
pub const MAX_PAUSE: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Default)]
pub struct Breaker {
    consecutive: u32,
    pause: Duration,
    open_until: Option<Instant>,
}

impl Breaker {
    /// May the provider be called at `now`?
    pub fn allows(&self, now: Instant) -> bool {
        self.open_until.is_none_or(|until| now >= until)
    }

    pub fn success(&mut self) {
        *self = Breaker::default();
    }

    /// Record a failure. Returns the pause if this failure opened the breaker.
    pub fn failure(&mut self, now: Instant) -> Option<Duration> {
        self.consecutive += 1;
        if self.consecutive < FAILURES_TO_OPEN {
            return None;
        }
        self.pause = if self.pause.is_zero() {
            FIRST_PAUSE
        } else {
            (self.pause * 2).min(MAX_PAUSE)
        };
        self.open_until = Some(now + self.pause);
        Some(self.pause)
    }

    pub fn consecutive_failures(&self) -> u32 {
        self.consecutive
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_after_three_failures_and_backs_off() {
        let t0 = Instant::now();
        let mut b = Breaker::default();
        assert!(b.allows(t0));
        assert_eq!(b.failure(t0), None);
        assert_eq!(b.failure(t0), None);
        assert_eq!(b.failure(t0), Some(FIRST_PAUSE));
        assert!(!b.allows(t0 + Duration::from_secs(4)));
        assert!(b.allows(t0 + FIRST_PAUSE));

        let t1 = t0 + FIRST_PAUSE;
        assert_eq!(b.failure(t1), Some(FIRST_PAUSE * 2));
        let mut t = t1;
        for _ in 0..20 {
            t += MAX_PAUSE;
            b.failure(t);
        }
        assert!(!b.allows(t + MAX_PAUSE - Duration::from_secs(1)));
        assert!(b.allows(t + MAX_PAUSE), "pause is capped");
    }

    #[test]
    fn success_resets() {
        let t0 = Instant::now();
        let mut b = Breaker::default();
        for _ in 0..3 {
            b.failure(t0);
        }
        b.success();
        assert!(b.allows(t0));
        assert_eq!(b.consecutive_failures(), 0);
        assert_eq!(b.failure(t0), None, "count starts over");
    }
}
