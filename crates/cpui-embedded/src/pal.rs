//! Platform Abstraction Layer (`Pal`) traits and single-threaded input state machine.
//!
//! Core UI and rendering logic depends only on [`Pal`], [`Clock`], [`InputSource`], and
//! [`DisplaySink`](crate::DisplaySink) / [`MonoPageSink`](crate::MonoPageSink), keeping
//! application and widget code completely free of platform `#[cfg]` attributes.

use core::fmt;

use crate::IRect;
use crate::ui::Input;

/// Monotonic millisecond clock (`u32` wraps every ~49.7 days; use [`elapsed_ms`] for deltas).
pub trait Clock {
    /// Current monotonic timestamp in milliseconds.
    fn now_ms(&self) -> u32;
}

/// Computes wrap-safe elapsed milliseconds between `now` and an earlier timestamp `since`.
#[inline]
pub const fn elapsed_ms(now: u32, since: u32) -> u32 {
    now.wrapping_sub(since)
}

/// Hardware or host input event polled in a single-threaded main loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum PalEvent {
    /// Pointer / touch moved to physical pixel `(x, y)`.
    PointerMove { x: i32, y: i32 },
    /// Pointer / touch pressed at physical pixel `(x, y)`.
    PointerDown { x: i32, y: i32 },
    /// Pointer / touch released at physical pixel `(x, y)`.
    PointerUp { x: i32, y: i32 },
    /// Move focus to the next interactive widget (Tab / Down / Encoder CW).
    FocusNext,
    /// Move focus to the previous interactive widget (Shift+Tab / Up / Encoder CCW).
    FocusPrev,
    /// Incremental value adjustment (Left/Right arrow or rotary encoder step).
    Adjust(i32),
    /// Activate focused widget (Enter / Space / GPIO confirm button).
    Confirm,
    /// Host window expose/resize or panel wake requiring a full screen refresh.
    RedrawRequested,
    /// Host requested clean shutdown (window close / Escape).
    Quit,
}

/// Non-blocking event source polled once per frame in a single-threaded loop.
pub trait InputSource {
    type Error;

    /// Pops the next queued input event, or `Ok(None)` when no more events are pending.
    fn poll_event(&mut self) -> Result<Option<PalEvent>, Self::Error>;
}

/// Unified Platform Abstraction Layer binding display sink, non-blocking input, and timer.
pub trait Pal {
    /// Concrete display sink (`DisplaySink<P>` or `MonoPageSink`).
    type Display;
    /// Platform input polling error type.
    type InputError;

    /// Physical pixel bounds of the display (`0..width × 0..height`).
    fn screen_bounds(&self) -> IRect;

    /// Mutable access to the underlying display sink for `render_strips` / `render_mono_pages`.
    fn display(&mut self) -> &mut Self::Display;

    /// Monotonic millisecond timestamp (SysTick on MCU, `Instant` on OS/Linux).
    fn now_ms(&self) -> u32;

    /// Polls the next pending hardware or window event without blocking.
    fn poll_event(&mut self) -> Result<Option<PalEvent>, Self::InputError>;
}

/// Custom `#![no_std]` error enum unifying display and input failures without requiring `std`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum PalError<D, I> {
    Display(D),
    Input(I),
}

impl<D: fmt::Display, I: fmt::Display> fmt::Display for PalError<D, I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Display(e) => write!(f, "display error: {e}"),
            Self::Input(e) => write!(f, "input error: {e}"),
        }
    }
}

#[cfg(feature = "std")]
impl<D, I> std::error::Error for PalError<D, I>
where
    D: fmt::Debug + fmt::Display,
    I: fmt::Debug + fmt::Display,
{
}

/// Per-frame aggregated input snapshot produced by [`InputTracker::begin_frame`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct FrameInput {
    /// Immediate-mode widget input snapshot for [`Ui::new`](crate::Ui::new).
    pub ui: Input,
    /// Currently focused widget index.
    pub focus_index: usize,
    /// Accumulated `PalEvent::Adjust` delta during this frame.
    pub adjust_delta: i32,
    /// True if any pointer, focus, confirm, or adjust state changed this frame.
    pub interacted: bool,
    /// True if the host requested a full screen redraw (expose/wake).
    pub redraw_requested: bool,
    /// True if the host requested application exit.
    pub quit_requested: bool,
}

/// Zero-allocation stateful tracker converting discrete [`PalEvent`]s into per-frame [`FrameInput`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputTracker {
    pointer: Option<(i32, i32)>,
    pointer_down: bool,
    focus_index: usize,
    focusable_count: usize,
}

impl InputTracker {
    /// Creates a new tracker with focus on widget `0`.
    pub const fn new() -> Self {
        Self {
            pointer: None,
            pointer_down: false,
            focus_index: 0,
            focusable_count: 0,
        }
    }

    /// Current focused widget index.
    #[inline]
    pub const fn focus_index(&self) -> usize {
        self.focus_index
    }

    /// Updates the known number of focusable widgets from the last rendered [`Ui::focusable_count`](crate::Ui::focusable_count),
    /// clamping/wrapping `focus_index` when needed.
    #[inline]
    pub fn sync_focusable_count(&mut self, count: usize) {
        self.focusable_count = count;
        if count > 0 && self.focus_index >= count {
            self.focus_index %= count;
        }
    }

    /// Drains all pending [`PalEvent`]s from `pal` and returns the aggregated [`FrameInput`].
    pub fn poll_frame<P: Pal>(&mut self, pal: &mut P) -> Result<FrameInput, P::InputError> {
        let mut out = FrameInput {
            ui: Input {
                pointer: self.pointer,
                pointer_down: self.pointer_down,
                pointer_clicked: false,
                confirm: false,
            },
            focus_index: self.focus_index,
            adjust_delta: 0,
            interacted: false,
            redraw_requested: false,
            quit_requested: false,
        };

        while let Some(ev) = pal.poll_event()? {
            self.apply_event(ev, &mut out);
        }

        out.ui.pointer = self.pointer;
        out.ui.pointer_down = self.pointer_down;
        out.focus_index = self.focus_index;
        Ok(out)
    }

    /// Applies a single [`PalEvent`] into `out` (useful when feeding events manually in tests or ISRs).
    pub fn apply_event(&mut self, ev: PalEvent, out: &mut FrameInput) {
        match ev {
            PalEvent::PointerMove { x, y } => {
                if self.pointer != Some((x, y)) {
                    self.pointer = Some((x, y));
                    out.interacted = true;
                }
            }
            PalEvent::PointerDown { x, y } => {
                self.pointer = Some((x, y));
                if !self.pointer_down {
                    self.pointer_down = true;
                    out.interacted = true;
                }
            }
            PalEvent::PointerUp { x, y } => {
                self.pointer = Some((x, y));
                if self.pointer_down {
                    self.pointer_down = false;
                    out.ui.pointer_clicked = true;
                }
                out.interacted = true;
            }
            PalEvent::FocusNext => {
                if self.focusable_count > 0 {
                    self.focus_index = (self.focus_index + 1) % self.focusable_count;
                } else {
                    self.focus_index = self.focus_index.saturating_add(1);
                }
                out.interacted = true;
            }
            PalEvent::FocusPrev => {
                if self.focusable_count > 0 {
                    self.focus_index =
                        (self.focus_index + self.focusable_count - 1) % self.focusable_count;
                } else {
                    self.focus_index = self.focus_index.saturating_sub(1);
                }
                out.interacted = true;
            }
            PalEvent::Adjust(delta) => {
                if delta != 0 {
                    out.adjust_delta = out.adjust_delta.saturating_add(delta);
                    out.interacted = true;
                }
            }
            PalEvent::Confirm => {
                out.ui.confirm = true;
                out.interacted = true;
            }
            PalEvent::RedrawRequested => {
                out.redraw_requested = true;
            }
            PalEvent::Quit => {
                out.quit_requested = true;
            }
        }
        out.ui.pointer = self.pointer;
        out.ui.pointer_down = self.pointer_down;
        out.focus_index = self.focus_index;
    }
}

/// Generic `#![no_std]` composite PAL assembling any display sink, [`InputSource`], and [`Clock`].
///
/// Ideal for bare-metal targets (`STM32`, `ESP32-C3`, `CH32`) where display, GPIO input, and
/// `SysTick` / `mtime` clock come from separate board peripherals.
pub struct EmbeddedPal<D, I, C> {
    bounds: IRect,
    display: D,
    input: I,
    clock: C,
}

impl<D, I, C> EmbeddedPal<D, I, C> {
    /// Wraps `display`, `input`, and `clock` into a unified [`Pal`] covering `bounds`.
    pub const fn new(bounds: IRect, display: D, input: I, clock: C) -> Self {
        Self {
            bounds,
            display,
            input,
            clock,
        }
    }

    /// Borrows the underlying display, input source, and clock.
    #[inline]
    pub const fn parts(&self) -> (&D, &I, &C) {
        (&self.display, &self.input, &self.clock)
    }

    /// Mutably borrows the underlying display, input source, and clock.
    #[inline]
    pub fn parts_mut(&mut self) -> (&mut D, &mut I, &mut C) {
        (&mut self.display, &mut self.input, &mut self.clock)
    }

    /// Consumes the PAL and returns `(display, input, clock)`.
    #[inline]
    pub fn into_parts(self) -> (D, I, C) {
        (self.display, self.input, self.clock)
    }
}

impl<D, I, C> Pal for EmbeddedPal<D, I, C>
where
    I: InputSource,
    C: Clock,
{
    type Display = D;
    type InputError = I::Error;

    #[inline]
    fn screen_bounds(&self) -> IRect {
        self.bounds
    }

    #[inline]
    fn display(&mut self) -> &mut Self::Display {
        &mut self.display
    }

    #[inline]
    fn now_ms(&self) -> u32 {
        self.clock.now_ms()
    }

    #[inline]
    fn poll_event(&mut self) -> Result<Option<PalEvent>, Self::InputError> {
        self.input.poll_event()
    }
}

/// Lock-free `AtomicU32` millisecond clock driven by a bare-metal `SysTick` or timer ISR.
#[cfg(target_has_atomic = "32")]
pub struct AtomicClock {
    ms: core::sync::atomic::AtomicU32,
}

#[cfg(target_has_atomic = "32")]
impl Default for AtomicClock {
    fn default() -> Self {
        Self::new(0)
    }
}

#[cfg(target_has_atomic = "32")]
impl AtomicClock {
    /// Creates an atomic millisecond counter initialized to `initial_ms`.
    pub const fn new(initial_ms: u32) -> Self {
        Self {
            ms: core::sync::atomic::AtomicU32::new(initial_ms),
        }
    }

    /// Advances the clock by `delta_ms` (safe to call from a timer/SysTick interrupt handler).
    #[inline]
    pub fn tick(&self, delta_ms: u32) {
        self.ms
            .fetch_add(delta_ms, core::sync::atomic::Ordering::Relaxed);
    }

    /// Sets the current millisecond timestamp directly.
    #[inline]
    pub fn set(&self, now_ms: u32) {
        self.ms.store(now_ms, core::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(target_has_atomic = "32")]
impl Clock for AtomicClock {
    #[inline]
    fn now_ms(&self) -> u32 {
        self.ms.load(core::sync::atomic::Ordering::Relaxed)
    }
}

impl<C: Clock + ?Sized> Clock for &C {
    #[inline]
    fn now_ms(&self) -> u32 {
        (**self).now_ms()
    }
}

/// No-op input source for display-only firmware or headless benchmarks.
#[derive(Debug, Clone, Copy, Default)]
pub struct NullInput;

impl InputSource for NullInput {
    type Error = core::convert::Infallible;

    #[inline]
    fn poll_event(&mut self) -> Result<Option<PalEvent>, Self::Error> {
        Ok(None)
    }
}
