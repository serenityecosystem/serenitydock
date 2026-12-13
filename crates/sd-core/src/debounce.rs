//! Save debouncing.
//!
//! Dragging the opacity slider produces dozens of changes a second; we want one
//! disk write shortly after the user lets go, and a guaranteed write within
//! `max_wait` even if changes never stop. The type holds no clock of its own:
//! callers pass `now`, which keeps it deterministic under test.

use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct Debouncer {
    quiet: Duration,
    max_wait: Duration,
    first_change: Option<Instant>,
    last_change: Option<Instant>,
}

impl Debouncer {
    pub fn new(quiet: Duration, max_wait: Duration) -> Debouncer {
        Debouncer {
            quiet,
            max_wait: max_wait.max(quiet),
            first_change: None,
            last_change: None,
        }
    }

    /// Record a change at `now`.
    pub fn touch(&mut self, now: Instant) {
        self.first_change.get_or_insert(now);
        self.last_change = Some(now);
    }

    pub fn is_pending(&self) -> bool {
        self.last_change.is_some()
    }

    /// When the pending write becomes due, if any. Use it as a timer deadline.
    pub fn deadline(&self) -> Option<Instant> {
        let first = self.first_change?;
        let last = self.last_change?;
        Some((last + self.quiet).min(first + self.max_wait))
    }

    /// True once if a write is due at `now`; resets the pending state.
    pub fn take_due(&mut self, now: Instant) -> bool {
        match self.deadline() {
            Some(deadline) if now >= deadline => {
                self.first_change = None;
                self.last_change = None;
                true
            }
            _ => false,
        }
    }

    /// Drop the pending state and report whether there was any (used on exit to
    /// decide on a final flush).
    pub fn take_pending(&mut self) -> bool {
        let pending = self.is_pending();
        self.first_change = None;
        self.last_change = None;
        pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn idle_debouncer_is_never_due() {
        let mut d = Debouncer::new(300 * MS, 2000 * MS);
        let t0 = Instant::now();
        assert!(d.deadline().is_none());
        assert!(!d.take_due(t0 + 10_000 * MS));
    }

    #[test]
    fn fires_after_quiet_period() {
        let mut d = Debouncer::new(300 * MS, 2000 * MS);
        let t0 = Instant::now();
        d.touch(t0);
        assert!(!d.take_due(t0 + 299 * MS));
        assert!(d.take_due(t0 + 300 * MS));
        assert!(!d.take_due(t0 + 301 * MS), "fires once");
    }

    #[test]
    fn new_changes_push_the_deadline() {
        let mut d = Debouncer::new(300 * MS, 2000 * MS);
        let t0 = Instant::now();
        d.touch(t0);
        d.touch(t0 + 200 * MS);
        assert!(!d.take_due(t0 + 400 * MS));
        assert!(d.take_due(t0 + 500 * MS));
    }

    #[test]
    fn continuous_changes_still_write_by_max_wait() {
        let mut d = Debouncer::new(300 * MS, 1000 * MS);
        let t0 = Instant::now();
        let mut t = t0;
        while t < t0 + 1000 * MS {
            d.touch(t);
            assert!(!d.take_due(t));
            t += 100 * MS;
        }
        assert!(d.take_due(t0 + 1000 * MS));
    }

    #[test]
    fn max_wait_is_never_shorter_than_quiet() {
        let mut d = Debouncer::new(500 * MS, 100 * MS);
        let t0 = Instant::now();
        d.touch(t0);
        assert_eq!(d.deadline(), Some(t0 + 500 * MS));
    }

    #[test]
    fn take_pending_reports_and_clears() {
        let mut d = Debouncer::new(300 * MS, 2000 * MS);
        assert!(!d.take_pending());
        d.touch(Instant::now());
        assert!(d.take_pending());
        assert!(!d.is_pending());
    }
}
