//! Integer motion primitives for strip renderers. All storage belongs to the caller.
use crate::{DamageList, IRect, Rgb565, StripBuffer};

/// Blend encoded RGB565 channels, 0 = source, 256 or more = destination.
#[inline]
pub fn mix_rgb565(a: Rgb565, b: Rgb565, phase: u32) -> Rgb565 {
    let phase = phase.min(256);
    let channel =
        |mask| (((a.0 as u32 & mask) * (256 - phase) + (b.0 as u32 & mask) * phase) >> 8) & mask;
    Rgb565((channel(0xf800) | channel(0x07e0) | channel(0x1f)) as u16)
}

/// Reversible quadratic ease-out. Observe the initial image before calling begin.
/// Time and period use the same caller-defined ticks. No internal allocation.
pub struct RasterFade<B> {
    bounds: IRect,
    cache: B,
    area: usize,
    damage: DamageList<1>,
    capturing: bool,
    duration: u32,
    period: u32,
    start: u64,
    last: u64,
    phase: u32,
}

impl<B: AsMut<[Rgb565]> + AsRef<[Rgb565]>> RasterFade<B> {
    /// Needs two packed frames. Returns None for an empty region or insufficient budget.
    pub fn new(bounds: IRect, mut cache: B, duration: u32, period: u32) -> Option<Self> {
        if bounds.is_empty() {
            return None;
        }
        let area = (bounds.width() as usize).checked_mul(bounds.height() as usize)?;
        cache
            .as_mut()
            .get_mut(..area.checked_mul(2)?)?
            .fill(Rgb565(0));
        Some(Self {
            bounds,
            cache,
            area,
            damage: DamageList::new(),
            capturing: false,
            duration,
            period,
            start: 0,
            last: 0,
            phase: 256,
        })
    }
    pub fn active(&self) -> bool {
        !self.damage.is_empty()
    }

    fn offset(&self, x: i32, y: i32) -> usize {
        (y - self.bounds.y0) as usize * self.bounds.width() as usize + (x - self.bounds.x0) as usize
    }
    /// Freeze the visible pixels, including an unfinished previous transition.
    pub fn begin(&mut self) {
        if self.capturing {
            return;
        }
        if let Some(r) = self.damage.union_bounds() {
            for y in r.y0..r.y1 {
                let start = self.offset(r.x0, y);
                let (a, b) = self.cache.as_mut().split_at_mut(self.area);
                for i in start..start + r.width() as usize {
                    a[i] = mix_rgb565(a[i], b[i], self.phase);
                }
            }
        }
        self.capturing = true;
        self.phase = 0;
    }
    /// Capture rendered targets and replace them with the currently visible blend.
    pub fn observe_strip(&mut self, strip: &mut StripBuffer<'_, Rgb565>) {
        let r = strip.rect();
        for (i, row) in strip
            .pixels_mut()
            .chunks_exact_mut(r.width() as usize)
            .enumerate()
        {
            self.observe(r.x0, r.y0 + i as i32, row);
        }
    }
    pub fn observe(&mut self, x: i32, y: i32, pixels: &mut [Rgb565]) {
        let row = self
            .bounds
            .intersect(IRect::new(x, y, pixels.len() as i32, 1));
        if row.is_empty() {
            return;
        }
        let pos = self.offset(row.x0, y);
        let skip = (row.x0 - x) as usize;
        let n = row.width() as usize;
        let src = &mut pixels[skip..skip + n];
        let (a, b) = self.cache.as_mut().split_at_mut(self.area);
        let (a, b) = (&mut a[pos..pos + n], &mut b[pos..pos + n]);
        if !self.capturing && self.damage.is_empty() {
            a.copy_from_slice(src);
            b.copy_from_slice(src);
            return;
        }
        for (i, p) in src.iter_mut().enumerate() {
            let px = row.x0 + i as i32;
            if self.capturing && *p != b[i] {
                self.damage.push(IRect::new(px, y, 1, 1));
            }
            b[i] = *p;
            if self
                .damage
                .union_bounds()
                .is_some_and(|r| r.contains(px, y))
            {
                *p = mix_rgb565(a[i], b[i], self.phase);
            } else {
                a[i] = b[i];
            }
        }
    }
    /// End capture and advance once. Repaint the returned rectangle using line().
    pub fn next(&mut self, now: u64, finish: bool) -> Option<IRect> {
        if self.capturing {
            self.capturing = false;
            self.start = now;
            self.last = now;
        }
        let r = self.damage.union_bounds()?;
        let duration = self.duration as u64;
        let elapsed = now.saturating_sub(self.start);
        let phase = if finish || elapsed >= duration {
            256
        } else {
            if now.saturating_sub(self.last) < self.period as u64 {
                return None;
            }
            let left = ((duration - elapsed) * 256 / duration) as u32;
            256 - (left * left).div_ceil(256)
        };
        self.last = now;
        if phase == self.phase {
            return None;
        }
        self.phase = phase;
        if phase == 256 {
            self.damage.clear();
            for y in r.y0..r.y1 {
                let start = self.offset(r.x0, y);
                let row = start..start + r.width() as usize;
                let (a, b) = self.cache.as_mut().split_at_mut(self.area);
                a[row.clone()].copy_from_slice(&b[row]);
            }
        }
        Some(r)
    }
    /// Write one in-bounds span of the current frame.
    pub fn line(&self, x: i32, y: i32, dst: &mut [Rgb565]) {
        assert!(self.bounds.contains(x, y) && dst.len() <= (self.bounds.x1 - x) as usize);
        let start = self.offset(x, y);
        let (a, b) = self.cache.as_ref().split_at(self.area);
        for (i, p) in dst.iter_mut().enumerate() {
            *p = mix_rgb565(a[start + i], b[start + i], self.phase);
        }
    }
}

/// Outward circular difference in half-pixel units. No tile cache required.
pub struct CircularReveal {
    x: i32,
    y: i32,
    bounds: IRect,
    max: i32,
}
impl CircularReveal {
    /// Reject empty or oversized viewports to keep squared distances in i32.
    pub fn new((x, y): (i32, i32), bounds: IRect) -> Option<Self> {
        if !bounds.contains(x, y) {
            return None;
        }
        let dx = x.abs_diff(bounds.x0).max(x.abs_diff(bounds.x1));
        let dy = y.abs_diff(bounds.y0).max(y.abs_diff(bounds.y1));
        if dx > 16384 || dy > 16384 {
            return None;
        }
        let (dx, dy) = (dx * 2 - 1, dy * 2 - 1);
        let max = (dx * dx + dy * dy - 1).isqrt() as i32 + 1;
        Some(Self { x, y, bounds, max })
    }
    pub fn radius(&self, permille: u16) -> i32 {
        (self.max * permille.min(1000) as i32 + 500) / 1000
    }
    fn half(&self, r: i32, y: i32) -> i32 {
        let d = r * r - (2 * (y - self.y) + 1).pow(2);
        if d <= 0 {
            0
        } else {
            ((d as u32).isqrt() as i32 + 1) / 2
        }
    }
    /// Emit clipped single-row spans for (from, to], in thousandths. Stale steps do nothing.
    pub fn ring(&self, from: u16, to: u16, mut emit: impl FnMut(IRect)) {
        let (inner, outer) = (self.radius(from), self.radius(to));
        if outer <= inner {
            return;
        }
        for y in self.bounds.y0..self.bounds.y1 {
            let (a, b) = (self.half(inner, y), self.half(outer, y));
            if b <= a {
                continue;
            }
            let mut span = |l: i32, r: i32| {
                let l = self.x.saturating_add(l).max(self.bounds.x0);
                let r = self.x.saturating_add(r).min(self.bounds.x1);
                if r > l {
                    emit(IRect::new(l, y, r - l, 1));
                }
            };
            if a == 0 {
                span(-b, b);
            } else {
                span(-b, -a);
                span(a, b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn budget_clipping_reversal_and_zero_duration() {
        let r = IRect::new(3, 2, 2, 1);
        let black = Rgb565(0);
        let white = Rgb565(0xffff);
        assert!(RasterFade::new(r, [black; 3], 100, 1).is_none());
        let mut f = RasterFade::new(r, [black; 4], 100, 1).unwrap();
        let mut row = [white; 3];
        f.begin();
        f.observe_strip(&mut StripBuffer::new(IRect::new(2, 2, 3, 1), &mut row).unwrap());
        assert_eq!(row, [white, black, black]);
        assert_eq!(f.next(10, false), None);
        assert_eq!(f.next(60, false), Some(r));
        f.line(3, 2, &mut row[1..]);
        assert_eq!(row[1], Rgb565(0xbdf7));
        f.begin();
        let mut back = [black; 2];
        f.observe(3, 2, &mut back);
        assert_eq!(back, row[1..]);
        assert_eq!(f.next(61, true), Some(r));
        f.line(3, 2, &mut back);
        assert_eq!(back, [black; 2]);
        let mut instant = RasterFade::new(r, [black; 4], 0, 10).unwrap();
        instant.begin();
        instant.observe(3, 2, &mut [white]);
        assert_eq!(instant.next(0, false), Some(IRect::new(3, 2, 1, 1)));
        assert!(!instant.active());
    }
    #[test]
    fn skipped_rings_cover_offset_view_once() {
        let r = IRect::new(-3, 4, 7, 5);
        let c = CircularReveal::new((-3, 4), r).unwrap();
        let mut hits = [0; 35];
        for (a, b) in [(0, 350), (350, 350), (350, 100), (350, 1000)] {
            c.ring(a, b, |s| {
                assert_eq!(s.intersect(r), s);
                for x in s.x0..s.x1 {
                    hits[((s.y0 - 4) * 7 + x + 3) as usize] += 1;
                }
            });
        }
        assert_eq!(hits, [1; 35]);
    }
}
