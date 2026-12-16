//! Integer animation for devices without floating-point hardware.
const ONE: u32 = 1 << 16;

/// Bounded Q16 curves. Use `Easing` for arbitrary cubic curves and overshoot.
#[derive(Clone, Copy, Debug)]
pub enum FixedEasing {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
}

impl FixedEasing {
    /// Map normalized time to progress; both saturate at 65536.
    pub fn at(self, t: u32) -> u32 {
        if t >= ONE {
            return ONE;
        }
        if t == 0 {
            return 0;
        }
        let r = ONE - t;
        match self {
            Self::Linear => t,
            Self::EaseIn => (t * t + 32768) >> 16,
            Self::EaseOut => ONE - ((r * r + 32768) >> 16),
            Self::EaseInOut if t < ONE / 2 => (t * t + 16384) >> 15,
            Self::EaseInOut => ONE - ((r * r + 16384) >> 15),
        }
    }
}

/// Caller-owned normalized animation track. Sample once per frame, not per strip.
/// Timestamps are monotonic wrapping milliseconds; latch completion via `sample`.
#[derive(Clone, Copy, Debug)]
pub struct FixedTransition {
    from: u32,
    to: u32,
    start: u32,
    duration: u16,
    curve: FixedEasing,
}

impl FixedTransition {
    pub const fn new(on: bool) -> Self {
        let value = if on { ONE } else { 0 };
        Self {
            from: value,
            to: value,
            start: 0,
            duration: 0,
            curve: FixedEasing::Linear,
        }
    }

    /// Set a new target without jumping. Repeating the same target does not restart it.
    pub fn set(&mut self, on: bool, now: u32, duration_ms: u16, curve: FixedEasing) {
        let to = if on { ONE } else { 0 };
        if to == self.to && duration_ms != 0 {
            return;
        }
        self.from = if duration_ms == 0 {
            to
        } else {
            self.sample(now)
        };
        self.to = to;
        self.start = now;
        self.duration = duration_ms;
        self.curve = curve;
    }

    pub fn active(&self) -> bool {
        self.from != self.to
    }

    /// Returns progress suitable for `Color::lerp_q16`.
    pub fn sample(&mut self, now: u32) -> u32 {
        let elapsed = now.wrapping_sub(self.start);
        if !self.active() || elapsed >= self.duration as u32 {
            self.from = self.to;
            return self.to;
        }
        let t = self.curve.at((elapsed << 16) / self.duration as u32);
        let distance = self.to.abs_diff(self.from);
        let delta = if distance == ONE {
            t
        } else {
            (distance * t + 32768) >> 16
        };
        if self.to > self.from {
            self.from + delta
        } else {
            self.from - delta
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Easing;

    #[test]
    fn curves_match_within_one_unit() {
        for (fixed, reference) in [
            (FixedEasing::Linear, Easing::Linear),
            (FixedEasing::EaseIn, Easing::EaseIn),
            (FixedEasing::EaseOut, Easing::EaseOut),
            (FixedEasing::EaseInOut, Easing::EaseInOut),
        ] {
            for t in 0..=ONE {
                let expected = reference.at(t as f32 / ONE as f32) * ONE as f32;
                assert!((fixed.at(t) as f32 - expected).abs() <= 1.0);
            }
        }
    }

    #[test]
    fn reversal_wrap_and_snap() {
        let mut track = FixedTransition::new(false);
        track.set(true, u32::MAX - 49, 100, FixedEasing::Linear);
        track.set(true, 0, 100, FixedEasing::Linear);
        assert_eq!(track.sample(0), ONE / 2);
        track.set(false, 0, 100, FixedEasing::EaseOut);
        assert_eq!(track.sample(0), ONE / 2);
        assert_eq!(track.sample(50), ONE / 8);
        assert_eq!(track.sample(100), 0);
        assert!(!track.active());
        track.set(true, 200, 0, FixedEasing::Linear);
        assert_eq!(track.sample(200), ONE);
        assert!(!track.active());
    }
}
