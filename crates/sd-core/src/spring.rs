//! Spring animation.
//!
//! A damped harmonic oscillator integrated with fixed sub-steps, which stays
//! stable whatever frame interval the caller reports. Parameters follow the
//! "response / damping fraction" convention: `response` is roughly the time
//! in seconds to reach the target, `damping` 1.0 means no overshoot and lower
//! values bounce.

use std::f64::consts::TAU;

/// Integration step. 240 Hz keeps the error negligible for UI springs.
const SUBSTEP: f64 = 1.0 / 240.0;
/// Longest frame we integrate. After a stall (sleep, debugger, a busy UI
/// thread) the spring jumps ahead instead of replaying seconds of motion.
const MAX_FRAME: f64 = 1.0 / 15.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringParams {
    pub response: f64,
    pub damping: f64,
}

impl SpringParams {
    /// Quick, no visible bounce. Used for hover feedback.
    pub const SNAPPY: SpringParams = SpringParams {
        response: 0.28,
        damping: 0.9,
    };
    /// Slight overshoot. Used for the notch opening.
    pub const BOUNCY: SpringParams = SpringParams {
        response: 0.42,
        damping: 0.72,
    };

    fn stiffness(&self) -> f64 {
        let w = TAU / self.response.max(0.01);
        w * w
    }

    fn friction(&self) -> f64 {
        4.0 * std::f64::consts::PI * self.damping.clamp(0.0, 2.0) / self.response.max(0.01)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    value: f64,
    velocity: f64,
    target: f64,
    params: SpringParams,
    /// Distance below which the spring counts as settled.
    epsilon: f64,
}

impl Spring {
    pub fn new(value: f64, params: SpringParams) -> Spring {
        let value = if value.is_finite() { value } else { 0.0 };
        Spring {
            value,
            velocity: 0.0,
            target: value,
            params,
            epsilon: 0.01,
        }
    }

    /// Settle threshold in the spring's own units (default 0.01, right for
    /// pixel values).
    pub fn with_epsilon(mut self, epsilon: f64) -> Spring {
        self.epsilon = epsilon.abs().max(f64::EPSILON);
        self
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn target(&self) -> f64 {
        self.target
    }

    pub fn set_target(&mut self, target: f64) {
        if target.is_finite() {
            self.target = target;
        }
    }

    /// Jump to `value` with no motion.
    pub fn snap(&mut self, value: f64) {
        if value.is_finite() {
            self.value = value;
            self.target = value;
            self.velocity = 0.0;
        }
    }

    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < self.epsilon && self.velocity.abs() < self.epsilon * 10.0
    }

    /// Advance by `dt` seconds. Returns true while still moving.
    pub fn step(&mut self, dt: f64) -> bool {
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let mut remaining = if dt.is_finite() {
            dt.clamp(0.0, MAX_FRAME)
        } else {
            0.0
        };
        let (k, c) = (self.params.stiffness(), self.params.friction());
        while remaining > 0.0 {
            let h = remaining.min(SUBSTEP);
            // Semi-implicit Euler: velocity first, then position.
            let accel = -k * (self.value - self.target) - c * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
            remaining -= h;
        }
        if !self.value.is_finite() || !self.velocity.is_finite() {
            self.snap(self.target);
        }
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(spring: &mut Spring, seconds: f64, fps: f64) -> (f64, f64) {
        let (mut min, mut max) = (spring.value(), spring.value());
        let frames = (seconds * fps).round() as usize;
        for _ in 0..frames {
            spring.step(1.0 / fps);
            min = min.min(spring.value());
            max = max.max(spring.value());
        }
        (min, max)
    }

    #[test]
    fn settles_on_target() {
        let mut s = Spring::new(0.0, SpringParams::SNAPPY);
        s.set_target(100.0);
        assert!(s.step(1.0 / 60.0));
        run(&mut s, 2.0, 60.0);
        assert!(s.is_settled());
        assert_eq!(s.value(), 100.0);
        assert!(!s.step(1.0 / 60.0), "no more frames once settled");
    }

    #[test]
    fn critically_damped_does_not_overshoot() {
        let mut s = Spring::new(
            0.0,
            SpringParams {
                response: 0.3,
                damping: 1.0,
            },
        );
        s.set_target(100.0);
        let (_, max) = run(&mut s, 2.0, 120.0);
        assert!(max <= 100.0 + 1e-6, "max {max}");
    }

    #[test]
    fn underdamped_overshoots_a_little() {
        let mut s = Spring::new(0.0, SpringParams::BOUNCY);
        s.set_target(100.0);
        let (_, max) = run(&mut s, 2.0, 60.0);
        assert!(max > 100.5 && max < 115.0, "max {max}");
    }

    #[test]
    fn frame_rate_does_not_change_the_motion_much() {
        let mut a = Spring::new(0.0, SpringParams::BOUNCY);
        let mut b = a;
        a.set_target(100.0);
        b.set_target(100.0);
        run(&mut a, 0.25, 60.0);
        run(&mut b, 0.25, 144.0);
        assert!(
            (a.value() - b.value()).abs() < 2.0,
            "{} vs {}",
            a.value(),
            b.value()
        );
    }

    #[test]
    fn a_long_stall_does_not_explode() {
        let mut s = Spring::new(0.0, SpringParams::BOUNCY);
        s.set_target(100.0);
        s.step(30.0);
        assert!(s.value().is_finite());
        assert!(s.value() > 0.0 && s.value() < 120.0);
        s.step(f64::NAN);
        assert!(s.value().is_finite());
    }

    #[test]
    fn non_finite_targets_are_ignored() {
        let mut s = Spring::new(5.0, SpringParams::SNAPPY);
        s.set_target(f64::INFINITY);
        assert_eq!(s.target(), 5.0);
        assert!(!s.step(0.016));
    }

    #[test]
    fn settles_within_a_reasonable_time() {
        for params in [SpringParams::SNAPPY, SpringParams::BOUNCY] {
            let mut s = Spring::new(36.0, params);
            s.set_target(132.0);
            let mut frames = 0;
            while s.step(1.0 / 60.0) {
                frames += 1;
                assert!(frames < 120, "{params:?} still moving after 2 s");
            }
        }
    }
}
