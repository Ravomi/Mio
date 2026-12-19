#![cfg_attr(not(feature = "std"), no_std)]

pub mod accel;
pub mod cjk_fonts;
pub mod damage;
pub mod declarative;
pub mod font;
pub mod frame;
mod geometry;
#[cfg(feature = "embedded")]
pub mod hal;
pub mod icon;
#[cfg(all(feature = "linux-fb", target_os = "linux"))]
pub mod linux_fb;
pub mod motion;
#[cfg(feature = "os")]
pub mod os;
pub mod pal;
pub mod pixel;
pub mod render;
pub mod surface;
pub mod text;
pub mod tier;
pub mod ui;

pub use accel::{
    AccelStats, AcceleratedStripBuffer, AsyncDisplaySink, ChromArt2dSim, DmaFrameStats, HwAccel2d,
    render_strips_accelerated_dma, render_strips_dma_ping_pong,
};
pub use cjk_fonts::{FONT_CJK_12_1BPP, FONT_CJK_15_4BPP, FONT_CJK_20_4BPP};
pub use cpui_icons::{Category as IconCategory, IconName, Placement as IconPlacement, Shape as IconShape};
pub use damage::{DamageList, MonoPage, PageIter, StripIter};
pub use declarative::{
    LayoutAxis, LayoutConstraint, MAX_UI_NODES, NodeKind, ParseErrorKind, RenderSummary,
    ResponsiveTokens, ScreenTier, SizeConstraint, SpecError, ThemeToken, UI_SPEC_VERSION,
    UiNode, UiSpec, VisibilityMask,
};
pub use font::{
    BitmapFont, FONT_5X7, Font5x7, PackedFont, PackedGlyph, TextFont, WrappedLineIter,
    draw_text_line, draw_text_wrapped, is_cjk_breakable, measure_text_wrapped,
};
pub use geometry::{Corners, Rect};
pub use icon::{draw_icon, draw_icon_rotated};
pub use motion::{AnimContext, AnimKey, Animator, Easing, Glide, Motion, Transition};
pub use pal::{
    AgentContext, AgentState, Clock, EmbeddedPal, FrameInput, GestureDirection, GestureKind,
    InputSource, InputTracker, MergedInput, NullInput, Pal, PalError, PalEvent, VoiceIntent,
};
pub use pixel::{Color, Mono1, Pixel, Rgb565, Xrgb8888};
pub use render::{DisplaySink, FrameStats, MonoPageSink, render_mono_pages, render_strips};
pub use surface::{Canvas, ClippedCanvas, MonoPageBuffer, StripBuffer};
pub use text::FixedText;
pub use tier::{
    AccelDmaBackend, BudgetError, LowRamMonoPageBackend, LowRamStripBackend, RenderBackend,
    RenderProfile, RenderTier, TierFrameStats,
};
pub use ui::{App, Axis, ButtonVariant, DialogAction, Input, Response, StatusState, Style, Theme, Tone, Ui};

/// Physical pixel bounds, exclusive right and bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct IRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl IRect {
    /// Canonical empty rectangle.
    pub const EMPTY: Self = Self {
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
    };

    /// Creates a physical-pixel rectangle from top-left `(x, y)` and size `(w, h)`.
    #[inline]
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        let w = if w < 0 { 0 } else { w };
        let h = if h < 0 { 0 } else { h };
        Self {
            x0: x,
            y0: y,
            x1: x.saturating_add(w),
            y1: y.saturating_add(h),
        }
    }

    /// Width in physical pixels (`0` if empty).
    #[inline]
    pub const fn width(self) -> i32 {
        if self.x1 > self.x0 {
            self.x1 - self.x0
        } else {
            0
        }
    }

    /// Height in physical pixels (`0` if empty).
    #[inline]
    pub const fn height(self) -> i32 {
        if self.y1 > self.y0 {
            self.y1 - self.y0
        } else {
            0
        }
    }

    /// Returns `true` when width or height is zero or negative.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    /// Returns whether physical pixel `(x, y)` lies inside `[x0, x1) × [y0, y1)`.
    #[inline]
    pub const fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }

    /// Returns the intersection of two physical rectangles (or [`Self::EMPTY`] if disjoint).
    #[inline]
    pub const fn intersect(self, other: Self) -> Self {
        let x0 = if self.x0 > other.x0 {
            self.x0
        } else {
            other.x0
        };
        let y0 = if self.y0 > other.y0 {
            self.y0
        } else {
            other.y0
        };
        let x1 = if self.x1 < other.x1 {
            self.x1
        } else {
            other.x1
        };
        let y1 = if self.y1 < other.y1 {
            self.y1
        } else {
            other.y1
        };
        if x0 >= x1 || y0 >= y1 {
            Self::EMPTY
        } else {
            Self { x0, y0, x1, y1 }
        }
    }

    /// Returns the smallest rectangle enclosing both `self` and `other`.
    #[inline]
    pub const fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self {
            x0: if self.x0 < other.x0 {
                self.x0
            } else {
                other.x0
            },
            y0: if self.y0 < other.y0 {
                self.y0
            } else {
                other.y0
            },
            x1: if self.x1 > other.x1 {
                self.x1
            } else {
                other.x1
            },
            y1: if self.y1 > other.y1 {
                self.y1
            } else {
                other.y1
            },
        }
    }

    /// Returns `true` if two non-empty rectangles overlap or share an edge.
    #[inline]
    pub const fn intersects_or_touches(self, other: Self) -> bool {
        if self.is_empty() || other.is_empty() {
            return false;
        }
        self.x0 <= other.x1 && other.x0 <= self.x1 && self.y0 <= other.y1 && other.y0 <= self.y1
    }

    /// Changed pixels of a stationary, opaque, square-ended horizontal bar.
    /// Both lengths are in pixels. Initial paint, style or layout changes need full redraw.
    pub fn bar_damage(self, old: u32, new: u32) -> Option<Self> {
        let edge = |n| self.x0.saturating_add_unsigned(n).min(self.x1);
        let x0 = edge(old.min(new));
        let x1 = edge(old.max(new));
        (self.y0 < self.y1 && x0 < x1).then_some(Self { x0, x1, ..self })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rounding() {
        for (v, expected) in [
            (-1.5, -1),
            (-0.5, 0),
            (0.5, 1),
            (0.5_f32.next_down(), 0),
            (f32::MAX, 1 << 28),
            (f32::NAN, 0),
        ] {
            assert_eq!(Rect::new(v, 0., 1., 1.).to_pixels(1.).x0, expected);
        }
        let left = Rect::new(-1.25, 0., 3., 1.);
        let right = Rect::new(left.right(), 0., 2., 1.);
        assert_eq!(left.to_pixels(1.5).x1, right.to_pixels(1.5).x0);
        assert_eq!(left.to_pixels_outer(1.).x0, -2);
    }
    #[test]
    fn compare_full_redraw() {
        let rect = IRect {
            x0: 16,
            y0: 40,
            x1: 268,
            y1: 72,
        };
        for old in 0..=253 {
            for new in 0..=253 {
                let damage = rect.bar_damage(old, new);
                for x in 0..284 {
                    let filled = |length: u32| (16..268).contains(&x) && x - 16 < length as i32;
                    assert_eq!(
                        damage.is_some_and(|r| (r.x0..r.x1).contains(&x)),
                        filled(old) != filled(new)
                    );
                }
            }
        }
        assert_eq!(rect.bar_damage(252, u32::MAX), None);
    }
}
