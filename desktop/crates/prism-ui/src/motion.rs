//! Springs and tweens. Pure math, no allocation; safe inside a 60–144 Hz loop.

use crate::tokens::{MotionTokens, SpringSpec};

/// Largest integration step. Bigger frame deltas are split so stiff springs stay stable.
const MAX_SUBSTEP: f32 = 1.0 / 240.0;
/// Longest delta accepted per frame (a hitch or a resume after sleep must not explode).
const MAX_FRAME_DT: f32 = 0.1;

/// A damped spring on one scalar, the same model as Compose/framer-motion springs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub spec: SpringSpec,
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    /// Considered settled when |target - value| and |velocity| are below these.
    pub rest_delta: f32,
    pub rest_speed: f32,
}

impl Spring {
    pub fn new(spec: SpringSpec, value: f32) -> Self {
        Self { spec, value, velocity: 0.0, target: value, rest_delta: 0.001, rest_speed: 0.01 }
    }

    pub fn tactile(value: f32) -> Self {
        Self::new(MotionTokens::get().spring.tactile, value)
    }
    pub fn carousel(value: f32) -> Self {
        Self::new(MotionTokens::get().spring.carousel, value)
    }
    pub fn expand(value: f32) -> Self {
        Self::new(MotionTokens::get().spring.expand, value)
    }

    /// Thresholds in the value's own units (e.g. 0.5 px for positions).
    pub fn with_rest(mut self, delta: f32, speed: f32) -> Self {
        self.rest_delta = delta;
        self.rest_speed = speed;
        self
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Jumps to `value` with no motion.
    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    /// Adds velocity (units/s), e.g. from a flick gesture.
    pub fn impulse(&mut self, velocity: f32) {
        self.velocity += velocity;
    }

    pub fn is_settled(&self) -> bool {
        (self.target - self.value).abs() <= self.rest_delta && self.velocity.abs() <= self.rest_speed
    }

    /// Advances by `dt` seconds. Returns `true` while still moving (caller should request a frame).
    pub fn step(&mut self, dt: f32) -> bool {
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let mut remaining = dt.clamp(0.0, MAX_FRAME_DT);
        let SpringSpec { stiffness, damping, mass } = self.spec;
        let inv_mass = 1.0 / mass.max(1e-4);
        while remaining > 0.0 {
            let h = remaining.min(MAX_SUBSTEP);
            // Semi-implicit Euler: stable for the stiffness range in the tokens.
            let force = -stiffness * (self.value - self.target) - damping * self.velocity;
            self.velocity += force * inv_mass * h;
            self.value += self.velocity * h;
            remaining -= h;
        }
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }
}

/// Turns CPU wake-up times into the time step each frame will actually be on screen for.
///
/// The screen shows frames a whole number of refresh periods apart, but the CPU never wakes exactly
/// on time (a few ms either way, and two frames back to back when the queue is empty). Animating by
/// the raw clock makes evenly shown frames move by uneven amounts, which reads as a lower frame rate.
/// Steps here are whole periods: at least one, more only when frames were really missed.
#[derive(Clone, Copy, Debug)]
pub struct FrameClock {
    period: f32,
    last: Option<std::time::Instant>,
    /// Real time not yet accounted for by the steps handed out.
    owed: f32,
}

impl Default for FrameClock {
    fn default() -> Self {
        Self { period: 1.0 / 60.0, last: None, owed: 0.0 }
    }
}

impl FrameClock {
    /// Refresh rate reported by the monitor. Whole numbers are fine (59 for 59.94): the period is
    /// refined from the measured cadence.
    pub fn set_refresh(&mut self, hz: f32) {
        if hz >= 24.0 {
            self.period = 1.0 / hz;
        }
    }

    /// Seconds to advance the animations for a frame starting at `now`. `rested`: nothing was moving
    /// before it, so the pause is not animation time.
    pub fn tick(&mut self, now: std::time::Instant, rested: bool) -> f32 {
        let last = self.last.replace(now);
        match last {
            Some(last) if !rested => self.step(now.saturating_duration_since(last).as_secs_f32()),
            _ => {
                self.owed = 0.0;
                self.period
            }
        }
    }

    fn step(&mut self, raw: f32) -> f32 {
        if (raw - self.period).abs() < self.period * 0.2 {
            self.period += (raw - self.period) * 0.05;
        }
        let owed = self.owed + raw.min(MAX_FRAME_DT);
        let frames = (owed / self.period).round().max(1.0);
        // Bounded so the back-to-back frames of a starting animation cannot hide a later miss.
        self.owed = (owed - frames * self.period).clamp(-0.4 * self.period, 0.4 * self.period);
        (frames * self.period).min(MAX_FRAME_DT)
    }
}

/// CSS-style cubic-bezier easing `[x1, y1, x2, y2]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CubicBezier {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl CubicBezier {
    pub const LINEAR: Self = Self { x1: 0.0, y1: 0.0, x2: 1.0, y2: 1.0 };

    pub fn from_array(a: [f32; 4]) -> Self {
        Self { x1: a[0], y1: a[1], x2: a[2], y2: a[3] }
    }

    fn sample(a1: f32, a2: f32, t: f32) -> f32 {
        let u = 1.0 - t;
        3.0 * u * u * t * a1 + 3.0 * u * t * t * a2 + t * t * t
    }

    fn slope(a1: f32, a2: f32, t: f32) -> f32 {
        let u = 1.0 - t;
        3.0 * u * u * a1 + 6.0 * u * t * (a2 - a1) + 3.0 * t * t * (1.0 - a2)
    }

    /// Eased progress for linear progress `x` in 0..=1.
    pub fn ease(&self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        if x <= 0.0 || x >= 1.0 {
            return x;
        }
        // Newton-Raphson, then bisection fallback.
        let mut t = x;
        for _ in 0..8 {
            let err = Self::sample(self.x1, self.x2, t) - x;
            if err.abs() < 1e-5 {
                return Self::sample(self.y1, self.y2, t);
            }
            let d = Self::slope(self.x1, self.x2, t);
            if d.abs() < 1e-6 {
                break;
            }
            t -= err / d;
        }
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        t = x;
        for _ in 0..24 {
            let v = Self::sample(self.x1, self.x2, t);
            if (v - x).abs() < 1e-5 {
                break;
            }
            if v < x {
                lo = t;
            } else {
                hi = t;
            }
            t = (lo + hi) * 0.5;
        }
        Self::sample(self.y1, self.y2, t)
    }
}

/// Named easings from the tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ease {
    Linear,
    Emphasized,
    Decelerate,
    Accelerate,
    Press,
}

impl Ease {
    pub fn curve(self) -> CubicBezier {
        let e = &MotionTokens::get().easing;
        match self {
            Ease::Linear => CubicBezier::LINEAR,
            Ease::Emphasized => CubicBezier::from_array(e.emphasized),
            Ease::Decelerate => CubicBezier::from_array(e.decelerate),
            Ease::Accelerate => CubicBezier::from_array(e.accelerate),
            Ease::Press => CubicBezier::from_array(e.press),
        }
    }
}

/// Named durations from the tokens, in seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duration {
    Instant,
    Fast,
    Base,
    Slow,
    Hero,
    Intro,
}

impl Duration {
    pub fn seconds(self) -> f32 {
        let d = &MotionTokens::get().duration;
        let ms = match self {
            Duration::Instant => d.instant,
            Duration::Fast => d.fast,
            Duration::Base => d.base,
            Duration::Slow => d.slow,
            Duration::Hero => d.hero,
            Duration::Intro => d.intro,
        };
        ms as f32 / 1000.0
    }
}

/// Time-based tween from `from` to `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tween {
    pub from: f32,
    pub to: f32,
    pub duration: f32,
    pub elapsed: f32,
    pub curve: CubicBezier,
}

impl Tween {
    pub fn new(from: f32, to: f32, duration: Duration, ease: Ease) -> Self {
        Self { from, to, duration: duration.seconds(), elapsed: 0.0, curve: ease.curve() }
    }

    /// Restarts toward `to` from the current value (no jump).
    pub fn retarget(&mut self, to: f32) {
        self.from = self.value();
        self.to = to;
        self.elapsed = 0.0;
    }

    pub fn value(&self) -> f32 {
        let p = if self.duration <= 0.0 { 1.0 } else { self.elapsed / self.duration };
        self.from + (self.to - self.from) * self.curve.ease(p)
    }

    pub fn is_done(&self) -> bool {
        self.elapsed >= self.duration
    }

    /// Returns `true` while still running.
    pub fn step(&mut self, dt: f32) -> bool {
        self.elapsed = (self.elapsed + dt.max(0.0)).min(self.duration);
        !self.is_done()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_settles_on_target() {
        for mut s in [Spring::tactile(0.0), Spring::carousel(0.0), Spring::expand(0.0)] {
            s = s.with_rest(0.0005, 0.005);
            s.set_target(1.0);
            let mut frames = 0;
            while s.step(1.0 / 60.0) {
                frames += 1;
                assert!(frames < 600, "spring did not settle in 10 s");
            }
            assert_eq!(s.value, 1.0);
            assert_eq!(s.velocity, 0.0);
        }
    }

    #[test]
    fn spring_is_frame_rate_independent() {
        let mut a = Spring::carousel(0.0);
        let mut b = Spring::carousel(0.0);
        a.set_target(100.0);
        b.set_target(100.0);
        for _ in 0..30 {
            a.step(1.0 / 60.0);
        }
        for _ in 0..72 {
            b.step(1.0 / 144.0);
        }
        assert!((a.value - b.value).abs() < 0.5, "{} vs {}", a.value, b.value);
    }

    #[test]
    fn huge_dt_is_clamped() {
        let mut s = Spring::tactile(0.0);
        s.set_target(1.0);
        s.step(30.0);
        assert!(s.value.is_finite() && s.value.abs() < 2.0);
    }

    fn steps_of(clock: &mut FrameClock, raw_ms: &[f32]) -> Vec<u32> {
        raw_ms.iter().map(|ms| (clock.step(ms / 1000.0) / clock.period).round() as u32).collect()
    }

    #[test]
    fn jittery_wakes_give_even_steps() {
        let mut c = FrameClock::default();
        c.set_refresh(120.0);
        assert!(steps_of(&mut c, &[2.0, 11.5, 6.1, 9.8, 7.0, 10.4, 6.4, 8.3]).iter().all(|&n| n == 1));
    }

    #[test]
    fn missed_frames_still_count() {
        let mut c = FrameClock::default();
        assert_eq!(steps_of(&mut c, &[2.0, 16.7, 33.3, 16.7, 50.0]), [1, 1, 2, 1, 3]);
    }

    #[test]
    fn period_follows_the_real_cadence_without_drifting() {
        let mut c = FrameClock::default();
        c.set_refresh(59.0);
        let total: f32 = (0..600).map(|_| c.step(1.0 / 59.94)).sum();
        assert!((total - 600.0 / 59.94).abs() < 0.02, "{total}");
        assert!((c.period - 1.0 / 59.94).abs() < 1e-5);
    }

    #[test]
    fn bezier_endpoints_and_monotonic() {
        let c = Ease::Emphasized.curve();
        assert_eq!(c.ease(0.0), 0.0);
        assert_eq!(c.ease(1.0), 1.0);
        let mut last = 0.0;
        for i in 1..=100 {
            let v = c.ease(i as f32 / 100.0);
            assert!(v >= last - 1e-4);
            last = v;
        }
        assert!((CubicBezier::LINEAR.ease(0.37) - 0.37).abs() < 1e-3);
    }

    #[test]
    fn tween_reaches_target() {
        let mut t = Tween::new(0.0, 10.0, Duration::Base, Ease::Decelerate);
        while t.step(1.0 / 60.0) {}
        assert_eq!(t.value(), 10.0);
        t.retarget(0.0);
        assert_eq!(t.value(), 10.0);
    }
}
