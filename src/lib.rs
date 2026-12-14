#![no_std]
mod geometry;
pub use geometry::{Corners, Rect};

/// Physical pixel bounds, exclusive right and bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl IRect {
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
