//! `#![no_std]` zero-heap animation engine ported from upstream `cpui::Motion`, `Easing`,
//! `Transition`, and `Glide`.
//!
//! Designed specifically for tile/strip/page-rendered embedded targets:
//! - Zero heap allocation: [`Animator`] stores transitions in a fixed `[AnimSlot; SLOTS]` array.
//! - Multi-pass strip/page safety: each slot steps at most once per `begin_frame(now_ms)` even when
//!   `App::ui` is re-invoked across 8 OLED pages or 60 ST7789 strips in the same frame.
//! - Automatic dirty-rectangle tracking & zero-byte idle settle: moving widgets automatically report
//!   their bounding [`IRect`] to [`Animator::collect_damage`], and once [`Animator::is_animating`]
//!   becomes `false`, bus traffic drops back to `0` bytes/frame.

use crate::IRect;
use crate::damage::DamageList;

mod fixed;
pub use fixed::{FixedEasing, FixedTransition};
mod raster;
pub use raster::{CircularReveal, RasterFade, mix_rgb565};

/// How a value moves toward its target: duration across `0.0..=1.0` (or full move in length mode)
/// and the [`Easing`] curve it follows (mirrors `cpui::Motion`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    /// Seconds for a change across the whole range (`0.0` jumps immediately).
    pub seconds: f32,
    /// Easing curve.
    pub easing: Easing,
}

impl Motion {
    /// Fast snappy widget state transition (`120 ms`, `EaseOut` — matches upstream CPUI default).
    pub const DEFAULT: Self = Self {
        seconds: 0.12,
        easing: Easing::EaseOut,
    };

    /// Smooth structural reveal for drawers, tabs, collapsibles, and toasts (`180 ms`, standard curve).
    pub const REVEAL: Self = Self {
        seconds: 0.18,
        easing: Easing::CubicBezier(0.2, 0.0, 0.0, 1.0),
    };

    /// Playful overshoot spring-like cubic Bézier (`220 ms`, subtle overshoot).
    pub const SPRING: Self = Self {
        seconds: 0.22,
        easing: Easing::CubicBezier(0.34, 1.56, 0.64, 1.0),
    };

    /// Smooth scroll glide duration (`160 ms`).
    pub const GLIDE: Self = Self {
        seconds: 0.16,
        easing: Easing::CubicBezier(0.16, 1.0, 0.3, 1.0),
    };

    /// Creates a [`Motion`] taking `seconds` with [`Easing::EaseOut`].
    #[inline]
    #[must_use]
    pub const fn new(seconds: f32) -> Self {
        Self {
            seconds,
            easing: Easing::EaseOut,
        }
    }

    /// Constant speed curve.
    #[inline]
    #[must_use]
    pub const fn linear(self) -> Self {
        self.easing(Easing::Linear)
    }

    /// Starts slowly and ends fast (`t²`).
    #[inline]
    #[must_use]
    pub const fn ease_in(self) -> Self {
        self.easing(Easing::EaseIn)
    }

    /// Starts fast and settles slowly (`1 - (1 - t)²`).
    #[inline]
    #[must_use]
    pub const fn ease_out(self) -> Self {
        self.easing(Easing::EaseOut)
    }

    /// Starts and settles slowly.
    #[inline]
    #[must_use]
    pub const fn ease_in_out(self) -> Self {
        self.easing(Easing::EaseInOut)
    }

    /// Follows cubic Bézier from `(0, 0)` to `(1, 1)` through `(x1, y1)` and `(x2, y2)`.
    #[inline]
    #[must_use]
    pub const fn cubic_bezier(self, x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        self.easing(Easing::CubicBezier(x1, y1, x2, y2))
    }

    /// Replaces the easing curve.
    #[inline]
    #[must_use]
    pub const fn easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }
}

impl Default for Motion {
    #[inline]
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Easing curve mapping normalized time `t` (`0.0..=1.0`) to normalized progress (mirrors `cpui::Easing`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Easing {
    /// Constant speed (`t`).
    Linear,
    /// Quadratic ease-in (`t²`).
    EaseIn,
    /// Quadratic ease-out (`1 - (1 - t)²`).
    EaseOut,
    /// Quadratic ease-in-out.
    EaseInOut,
    /// Cubic Bézier through `(x1, y1)` and `(x2, y2)`. `y` values outside `0..=1` overshoot.
    CubicBezier(f32, f32, f32, f32),
}

impl Easing {
    /// Evaluates the curve at normalized time `t` (`0.0..=1.0`).
    #[must_use]
    pub fn at(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t,
            Self::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Self::EaseInOut if t < 0.5 => 2.0 * t * t,
            Self::EaseInOut => 1.0 - 2.0 * (1.0 - t) * (1.0 - t),
            Self::CubicBezier(x1, y1, x2, y2) => {
                let (x1, x2) = (x1.clamp(0.0, 1.0), x2.clamp(0.0, 1.0));
                bezier(y1, y2, bezier_param(x1, x2, t))
            }
        }
    }
}

#[inline]
fn bezier(c1: f32, c2: f32, s: f32) -> f32 {
    let r = 1.0 - s;
    3.0 * r * r * s * c1 + 3.0 * r * s * s * c2 + s * s * s
}

/// Solves `bezier(x1, x2, s) == x` via 8 Newton-Raphson iterations with 32-step bisection fallback.
fn bezier_param(x1: f32, x2: f32, x: f32) -> f32 {
    let mut s = x;
    for _ in 0..8 {
        let error = bezier(x1, x2, s) - x;
        if error.abs() < 1e-6 {
            return s;
        }
        let r = 1.0 - s;
        let slope = 3.0 * r * r * x1 + 6.0 * r * s * (x2 - x1) + 3.0 * s * s * (1.0 - x2);
        if slope.abs() < 1e-6 {
            break;
        }
        s -= error / slope;
        if !(0.0..=1.0).contains(&s) {
            break;
        }
    }
    let (mut low, mut high) = (0.0f32, 1.0f32);
    s = x;
    for _ in 0..32 {
        let found = bezier(x1, x2, s);
        if (found - x).abs() < 1e-6 {
            break;
        }
        if found < x {
            low = s;
        } else {
            high = s;
        }
        s = 0.5 * (low + high);
    }
    s
}

/// Smoothly retargetable scalar transition (ported from upstream `cpui::context::Transition`).
///
/// Reversing or changing `target` mid-flight starts a fresh curve from the currently `shown` value,
/// avoiding velocity discontinuities or visual jumps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transition {
    from: f32,
    to: f32,
    progress: f32,
    shown: f32,
}

impl Transition {
    /// Creates a settled transition resting at `value`.
    #[inline]
    pub const fn at(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            progress: 1.0,
            shown: value,
        }
    }

    /// Current interpolated value.
    #[inline]
    pub const fn shown(&self) -> f32 {
        self.shown
    }

    /// Current target value.
    #[inline]
    pub const fn target(&self) -> f32 {
        self.to
    }

    /// Whether the transition is still moving toward its target.
    #[inline]
    pub fn is_active(&self) -> bool {
        self.progress < 1.0 && (self.shown - self.to).abs() > 1e-5
    }

    /// Advances `dt` seconds toward `target` where a `1.0`-unit span takes `motion.seconds`.
    pub fn step_range(&mut self, target: f32, dt: f32, motion: Motion) -> f32 {
        if (target - self.to).abs() > 1e-6 {
            self.from = self.shown;
            self.to = target;
            self.progress = 0.0;
        }
        let duration = motion.seconds * (self.to - self.from).abs();
        self.advance(dt, duration, motion.easing)
    }

    /// Advances `dt` seconds toward `target` where the entire distance `|to - from|` takes `motion.seconds`
    /// regardless of pixel span (matches upstream `Context::animate_length`).
    pub fn step_length(&mut self, target: f32, dt: f32, motion: Motion) -> f32 {
        if (target - self.to).abs() > 1e-6 {
            self.from = self.shown;
            self.to = target;
            self.progress = 0.0;
        }
        let span = (self.to - self.from).abs();
        let duration = if span > 1e-5 { motion.seconds } else { 0.0 };
        self.advance(dt, duration, motion.easing)
    }

    fn advance(&mut self, dt: f32, duration: f32, easing: Easing) -> f32 {
        self.progress = if duration > 1e-6 {
            (self.progress + dt.max(0.0) / duration).min(1.0)
        } else {
            1.0
        };
        if self.progress >= 1.0 {
            self.shown = self.to;
        } else {
            let eased = easing.at(self.progress);
            self.shown = self.from + (self.to - self.from) * eased;
        }
        self.shown
    }
}

/// Quintic ease-out smooth scroll glide (`1 - (1 - t)^5`, ported from upstream `cpui::inertia::Glide`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide {
    from: f32,
    to: f32,
    elapsed: f32,
    duration: f32,
}

impl Glide {
    /// Default smooth scroll glide duration (`160 ms`).
    pub const DEFAULT_SECONDS: f32 = 0.16;

    /// Creates a stationary glide at `pos`.
    #[inline]
    pub const fn at(pos: f32) -> Self {
        Self {
            from: pos,
            to: pos,
            elapsed: 1.0,
            duration: 0.0,
        }
    }

    /// Smoothly retargets the scroll position to `target` over `duration_secs`.
    pub fn set_target(&mut self, target: f32, duration_secs: f32) {
        if (target - self.to).abs() > 0.01 {
            self.from = self.position();
            self.to = target;
            self.elapsed = 0.0;
            self.duration = duration_secs.max(0.0);
        }
    }

    /// Advances by `dt` seconds and returns the current pixel scroll position.
    pub fn step(&mut self, dt: f32) -> f32 {
        if self.duration <= 1e-6 {
            self.elapsed = 1.0;
            return self.to;
        }
        self.elapsed = (self.elapsed + dt.max(0.0)).min(self.duration);
        self.position()
    }

    /// Current interpolated scroll offset.
    #[inline]
    pub fn position(&self) -> f32 {
        if self.duration <= 1e-6 || self.elapsed >= self.duration {
            return self.to;
        }
        let t = (self.elapsed / self.duration).clamp(0.0, 1.0);
        let r = 1.0 - t;
        let quintic = 1.0 - r * r * r * r * r;
        self.from + (self.to - self.from) * quintic
    }

    /// Returns `true` while the scroll offset is still gliding toward `to`.
    #[inline]
    pub fn is_moving(&self) -> bool {
        self.duration > 1e-6 && self.elapsed < self.duration && (self.position() - self.to).abs() > 0.25
    }
}

/// Zero-heap hashed animation key (`u64` FNV-1a) replacing `std::hash::RandomState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimKey(pub u64);

impl AnimKey {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;

    /// Hashes an arbitrary byte slice with 64-bit FNV-1a.
    #[inline]
    pub const fn from_bytes(bytes: &[u8]) -> Self {
        let mut h = Self::FNV_OFFSET;
        let mut i = 0;
        while i < bytes.len() {
            h ^= bytes[i] as u64;
            h = h.wrapping_mul(Self::FNV_PRIME);
            i += 1;
        }
        Self(h)
    }

    /// Mixes a child sub-key or index into this key.
    #[inline]
    pub const fn with_index(self, idx: usize) -> Self {
        let bytes = (idx as u64).to_le_bytes();
        let mut h = self.0;
        let mut i = 0;
        while i < 8 {
            h ^= bytes[i] as u64;
            h = h.wrapping_mul(Self::FNV_PRIME);
            i += 1;
        }
        Self(h)
    }
}

impl From<&str> for AnimKey {
    #[inline]
    fn from(s: &str) -> Self {
        Self::from_bytes(s.as_bytes())
    }
}

impl From<u32> for AnimKey {
    #[inline]
    fn from(v: u32) -> Self {
        Self::from_bytes(&v.to_le_bytes())
    }
}

impl From<usize> for AnimKey {
    #[inline]
    fn from(v: usize) -> Self {
        Self::from_bytes(&(v as u64).to_le_bytes())
    }
}

impl From<(&str, usize)> for AnimKey {
    #[inline]
    fn from((s, idx): (&str, usize)) -> Self {
        Self::from_bytes(s.as_bytes()).with_index(idx)
    }
}

#[derive(Clone, Copy)]
struct AnimSlot {
    occupied: bool,
    key: u64,
    slot: u8,
    fade_auto_drop: bool,
    trans: Transition,
    last_seen_gen: u32,
    stepped_gen: u32,
    moved_this_frame: bool,
}

impl AnimSlot {
    const EMPTY: Self = Self {
        occupied: false,
        key: 0,
        slot: 0,
        fade_auto_drop: false,
        trans: Transition::at(0.0),
        last_seen_gen: 0,
        stepped_gen: 0,
        moved_this_frame: false,
    };
}

/// Fixed-capacity `#![no_std]` zero-heap animation coordinator and dirty-rect tracker.
///
/// Attach to a [`crate::Ui`] via `ui.with_animator(&mut animator)` to enable automatic smooth
/// transitions on built-in widgets (`switch`, `tabs`, `segmented`, `progress`, `slider`,
/// `checkbox`, `radio`, `collapsible`, `toast`, `dialog`, `list_smooth`) as well as custom
/// `ui.animate(key, target)` and `ui.animate_with(key, target, motion)` calls.
pub struct Animator<const SLOTS: usize = 32, const DIRTY: usize = 16> {
    slots: [AnimSlot; SLOTS],
    dirty: DamageList<DIRTY>,
    last_ms: Option<u32>,
    dt: f32,
    motion_scale: f32,
    frame_gen: u32,
    animating: bool,
}

impl<const SLOTS: usize, const DIRTY: usize> Default for Animator<SLOTS, DIRTY> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const SLOTS: usize, const DIRTY: usize> Animator<SLOTS, DIRTY> {
    /// Creates a zero-heap [`Animator`] with all slots empty.
    #[inline]
    pub const fn new() -> Self {
        Self {
            slots: [AnimSlot::EMPTY; SLOTS],
            dirty: DamageList::new(),
            last_ms: None,
            dt: 0.0,
            motion_scale: 1.0,
            frame_gen: 0,
            animating: false,
        }
    }

    /// Global duration multiplier (`1.0` = normal, `0.0` = instant/reduced-motion, `2.0` = 2× slower).
    #[inline]
    pub fn set_motion_scale(&mut self, scale: f32) {
        self.motion_scale = scale.max(0.0);
    }

    /// Current duration multiplier.
    #[inline]
    pub const fn motion_scale(&self) -> f32 {
        self.motion_scale
    }

    /// Last frame delta time in seconds.
    #[inline]
    pub const fn dt(&self) -> f32 {
        self.dt
    }

    /// Begins a new logical UI frame at `now_ms` (from [`crate::Pal::now_ms`]).
    ///
    /// Call once per frame *before* `render_mono_pages` / `render_strips`. All strip or page passes
    /// within the same frame share the exact same stepped values!
    pub fn begin_frame(&mut self, now_ms: u32) {
        let raw_dt = match self.last_ms {
            Some(prev) => (now_ms.wrapping_sub(prev) as f32) * 0.001,
            None => 0.0,
        };
        self.last_ms = Some(now_ms);
        // Clamp dt to 100 ms so waking after a long idle sleep eases smoothly instead of teleporting.
        self.dt = raw_dt.clamp(0.0, 0.100);
        self.frame_gen = self.frame_gen.wrapping_add(1).max(1);
        self.dirty.clear();
        self.animating = false;

        // Evict stale slots not referenced in the last 2 frames, or settled fade-out slots.
        let cur_gen = self.frame_gen;
        let mut i = 0;
        while i < SLOTS {
            if self.slots[i].occupied {
                self.slots[i].moved_this_frame = false;
                let age = cur_gen.wrapping_sub(self.slots[i].last_seen_gen);
                let finished_fade = self.slots[i].fade_auto_drop
                    && !self.slots[i].trans.is_active()
                    && self.slots[i].trans.shown() <= 1e-4;
                if age > 2 || finished_fade {
                    self.slots[i] = AnimSlot::EMPTY;
                }
            }
            i += 1;
        }
    }

    /// Returns `true` if at least one transition is still in flight and needs another frame.
    ///
    /// When `false`, the display has settled and the main loop can skip redraws (`0` bus bytes).
    #[inline]
    pub const fn is_animating(&self) -> bool {
        self.animating
    }

    /// Number of currently occupied transition slots.
    pub fn active_slots(&self) -> usize {
        self.slots.iter().filter(|s| s.occupied).count()
    }

    /// Appends bounding rectangles of all widgets currently animating into `out`.
    pub fn collect_damage<const N: usize>(&self, out: &mut DamageList<N>) {
        for r in self.dirty.as_slice() {
            out.push(*r);
        }
    }

    /// Manually marks `rect` as animated during this frame (e.g. for custom `ui.animate` canvases).
    pub fn mark_dirty(&mut self, rect: IRect) {
        if !rect.is_empty() {
            self.dirty.push(rect);
        }
    }
}

/// Object-safe trait allowing [`crate::Ui`] to drive any [`Animator<SLOTS, DIRTY>`] without adding
/// const-generic noise to [`crate::Ui`] or [`crate::App`].
pub trait AnimContext {
    /// Eases normalized or scalar `target` (duration scaled by range `|to - from|`).
    fn step_range(
        &mut self,
        key: AnimKey,
        slot: u8,
        target: f32,
        motion: Motion,
        dirty_rect: Option<IRect>,
    ) -> f32;

    /// Eases pixel length/coordinate `target` (whole move takes `motion.seconds`).
    fn step_length(
        &mut self,
        key: AnimKey,
        slot: u8,
        target: f32,
        motion: Motion,
        dirty_rect: Option<IRect>,
    ) -> f32;

    /// Fades `0.0 -> 1.0` when `on` becomes `true` (starting from `0.0` on first mount) and
    /// drops the slot once settled back at `0.0` (matches upstream `Context::fade`).
    fn fade(
        &mut self,
        key: AnimKey,
        slot: u8,
        on: bool,
        motion: Motion,
        dirty_rect: Option<IRect>,
    ) -> f32;

    /// Registers a widget rectangle that depends on an active animation.
    fn record_dirty(&mut self, rect: IRect);
}

impl<const SLOTS: usize, const DIRTY: usize> Animator<SLOTS, DIRTY> {
    fn find_or_insert(&mut self, key: u64, slot: u8, init_val: f32, fade_mode: bool) -> Option<usize> {
        let mut free_idx = None;
        let mut oldest_idx = 0usize;
        let mut oldest_age = 0u32;

        for i in 0..SLOTS {
            if self.slots[i].occupied {
                if self.slots[i].key == key && self.slots[i].slot == slot {
                    return Some(i);
                }
                let age = self.frame_gen.wrapping_sub(self.slots[i].last_seen_gen);
                if age >= oldest_age {
                    oldest_age = age;
                    oldest_idx = i;
                }
            } else if free_idx.is_none() {
                free_idx = Some(i);
            }
        }

        if SLOTS == 0 {
            return None;
        }
        let idx = free_idx.unwrap_or(oldest_idx);
        self.slots[idx] = AnimSlot {
            occupied: true,
            key,
            slot,
            fade_auto_drop: fade_mode,
            trans: Transition::at(init_val),
            last_seen_gen: self.frame_gen,
            stepped_gen: 0,
            moved_this_frame: false,
        };
        Some(idx)
    }

    #[allow(clippy::too_many_arguments)]
    fn drive_slot(
        &mut self,
        key: AnimKey,
        slot: u8,
        target: f32,
        motion: Motion,
        length_mode: bool,
        fade_mode: bool,
        init_val: f32,
        dirty_rect: Option<IRect>,
    ) -> f32 {
        if self.motion_scale <= 0.0 || motion.seconds <= 0.0 {
            return target;
        }
        let Some(idx) = self.find_or_insert(key.0, slot, init_val, fade_mode) else {
            return target;
        };
        let frame_gen = self.frame_gen.max(1);
        let dt = self.dt;
        let scaled_motion = Motion {
            seconds: motion.seconds * self.motion_scale,
            easing: motion.easing,
        };

        let entry = &mut self.slots[idx];
        entry.last_seen_gen = frame_gen;
        if entry.stepped_gen != frame_gen {
            let prev = entry.trans.shown();
            if length_mode {
                entry.trans.step_length(target, dt, scaled_motion);
            } else {
                entry.trans.step_range(target, dt, scaled_motion);
            }
            entry.stepped_gen = frame_gen;
            entry.moved_this_frame =
                (entry.trans.shown() - prev).abs() > 1e-5 || entry.trans.is_active();
        }

        let shown = entry.trans.shown();
        let active = entry.trans.is_active() || entry.moved_this_frame;
        if active {
            if entry.trans.is_active() {
                self.animating = true;
            }
            if let Some(r) = dirty_rect
                && !r.is_empty()
            {
                self.dirty.push(r);
            }
        }
        shown
    }
}

impl<const SLOTS: usize, const DIRTY: usize> AnimContext for Animator<SLOTS, DIRTY> {
    fn step_range(
        &mut self,
        key: AnimKey,
        slot: u8,
        target: f32,
        motion: Motion,
        dirty_rect: Option<IRect>,
    ) -> f32 {
        self.drive_slot(key, slot, target, motion, false, false, target, dirty_rect)
    }

    fn step_length(
        &mut self,
        key: AnimKey,
        slot: u8,
        target: f32,
        motion: Motion,
        dirty_rect: Option<IRect>,
    ) -> f32 {
        self.drive_slot(key, slot, target, motion, true, false, target, dirty_rect)
    }

    fn fade(
        &mut self,
        key: AnimKey,
        slot: u8,
        on: bool,
        motion: Motion,
        dirty_rect: Option<IRect>,
    ) -> f32 {
        let exists = self
            .slots
            .iter()
            .any(|s| s.occupied && s.key == key.0 && s.slot == slot);
        if !exists && !on {
            return 0.0;
        }
        let target = if on { 1.0 } else { 0.0 };
        self.drive_slot(key, slot, target, motion, false, true, 0.0, dirty_rect)
    }

    fn record_dirty(&mut self, rect: IRect) {
        self.mark_dirty(rect);
    }
}
