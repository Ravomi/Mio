//! `#![no_std]` zero-heap vector icon rasterizer for [`cpui_icons`].
//!
//! Renders any of the 200+ vector icons in [`cpui_icons::IconName`] (`Shape::Line`, `Shape::Circle`,
//! `Shape::Arc` on the `24 × 24` CPUI grid) onto any [`Canvas`] (`MonoPageBuffer` for 1-bit OLEDs,
//! `StripBuffer<Rgb565>` for SPI TFTs, or `StripBuffer<Xrgb8888>` for Linux MPUs & Desktop).
//!
//! Uses [`IconName::placement`] pixel-grid stem snapping for upright icons so straight lines land
//! crisply on physical pixels even at small `10×10` or `12×12` sizes.

use core::f32::consts::PI;

use cpui_icons::{GRID, IconName, STROKE_WIDTH, Shape};

use crate::IRect;
use crate::pixel::Color;
use crate::surface::Canvas;

/// Draws an upright [`IconName`] inside `[x, x + size) × [y, y + size)` on `canvas`.
pub fn draw_icon<C: Canvas + ?Sized>(
    canvas: &mut C,
    name: IconName,
    x: i32,
    y: i32,
    size: i32,
    color: Color,
) {
    draw_icon_rotated(canvas, name, x, y, size, 0.0, color);
}

/// Draws [`IconName`] rotated clockwise by `angle_deg` degrees around the icon's center.
///
/// Useful for animated disclosure chevrons (`0° -> 90°`) and smooth spinning `Loader`/`Refresh` icons!
pub fn draw_icon_rotated<C: Canvas + ?Sized>(
    canvas: &mut C,
    name: IconName,
    x: i32,
    y: i32,
    size: i32,
    angle_deg: f32,
    color: Color,
) {
    if size <= 0 {
        return;
    }
    let bounds = IRect::new(x, y, size, size);
    if bounds.intersect(canvas.clip_rect()).is_empty() {
        return;
    }

    let side_f = size as f32;
    let raw_stroke = (STROKE_WIDTH * side_f / GRID).max(1.0);
    let upright = libm::fabsf(angle_deg) < 0.1;

    let (origin_x, origin_y, scale) = if upright {
        let place = name.placement(side_f, raw_stroke);
        (
            x as f32 + place.offset.0,
            y as f32 + place.offset.1,
            place.side / GRID,
        )
    } else {
        (x as f32, y as f32, side_f / GRID)
    };

    // Half-stroke thickness in pixels (`0.5` for <= 14px icons -> crisp 1px lines; larger for >= 18px).
    let half_w = if size <= 15 {
        0.52
    } else {
        (raw_stroke * 0.45).max(0.65)
    };

    let rad = angle_deg * (PI / 180.0);
    let (sin_a, cos_a) = if upright {
        (0.0f32, 1.0f32)
    } else {
        (libm::sinf(rad), libm::cosf(rad))
    };
    let cx_grid = GRID * 0.5;
    let cy_grid = GRID * 0.5;

    let map_pt = |gx: f32, gy: f32| -> (f32, f32) {
        let (rx, ry) = if upright {
            (gx, gy)
        } else {
            let dx = gx - cx_grid;
            let dy = gy - cy_grid;
            (
                cx_grid + dx * cos_a - dy * sin_a,
                cy_grid + dx * sin_a + dy * cos_a,
            )
        };
        (origin_x + rx * scale, origin_y + ry * scale)
    };

    for shape in &name.shapes() {
        match *shape {
            Shape::Line { from, to } => {
                let p0 = map_pt(from.0, from.1);
                let p1 = map_pt(to.0, to.1);
                raster_segment(canvas, bounds, p0, p1, half_w, color);
            }
            Shape::Circle { center, radius } => {
                raster_arc(
                    canvas,
                    bounds,
                    map_pt(center.0, center.1),
                    radius * scale,
                    0.0,
                    360.0,
                    half_w,
                    color,
                );
            }
            Shape::Arc {
                center,
                radius,
                start,
                end,
            } => {
                raster_arc(
                    canvas,
                    bounds,
                    map_pt(center.0, center.1),
                    radius * scale,
                    start + angle_deg,
                    end + angle_deg,
                    half_w,
                    color,
                );
            }
        }
    }
}

fn raster_segment<C: Canvas + ?Sized>(
    canvas: &mut C,
    bounds: IRect,
    p0: (f32, f32),
    p1: (f32, f32),
    half_w: f32,
    color: Color,
) {
    let clip = bounds.intersect(canvas.clip_rect());
    if clip.is_empty() {
        return;
    }

    // Fast integer Bresenham for crisp 1px strokes at small sizes (`half_w <= 0.6`).
    if half_w <= 0.6 {
        let mut x0 = libm:: floorf(p0.0 + 0.5) as i32;
        let mut y0 = libm::floorf(p0.1 + 0.5) as i32;
        let x1 = libm::floorf(p1.0 + 0.5) as i32;
        let y1 = libm::floorf(p1.1 + 0.5) as i32;
        // Clamp endpoints to icon box `[bounds.x0, bounds.x1 - 1]` so placement offsets stay inside.
        x0 = x0.clamp(bounds.x0, bounds.x1 - 1);
        y0 = y0.clamp(bounds.y0, bounds.y1 - 1);
        let x1 = x1.clamp(bounds.x0, bounds.x1 - 1);
        let y1 = y1.clamp(bounds.y0, bounds.y1 - 1);

        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            if clip.contains(x0, y0) {
                canvas.set_pixel(x0, y0, color);
            }
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
        return;
    }

    // Thick round-cap capsule distance field for larger icon sizes (`>= 16px`).
    let min_x = (libm::floorf(p0.0.min(p1.0) - half_w - 1.0) as i32).max(clip.x0);
    let max_x = (libm::ceilf(p0.0.max(p1.0) + half_w + 1.0) as i32).min(clip.x1 - 1);
    let min_y = (libm::floorf(p0.1.min(p1.1) - half_w - 1.0) as i32).max(clip.y0);
    let max_y = (libm::ceilf(p0.1.max(p1.1) + half_w + 1.0) as i32).min(clip.y1 - 1);

    let vx = p1.0 - p0.0;
    let vy = p1.1 - p0.1;
    let len_sq = vx * vx + vy * vy;
    let r_sq = half_w * half_w;

    for py in min_y..=max_y {
        let fy = py as f32 + 0.5;
        for px in min_x..=max_x {
            let fx = px as f32 + 0.5;
            let t = if len_sq > 1e-6 {
                (((fx - p0.0) * vx + (fy - p0.1) * vy) / len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let cx = p0.0 + t * vx;
            let cy = p0.1 + t * vy;
            let dx = fx - cx;
            let dy = fy - cy;
            if dx * dx + dy * dy <= r_sq {
                canvas.set_pixel(px, py, color);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn raster_arc<C: Canvas + ?Sized>(
    canvas: &mut C,
    bounds: IRect,
    center: (f32, f32),
    radius: f32,
    start_deg: f32,
    end_deg: f32,
    half_w: f32,
    color: Color,
) {
    if radius <= 0.1 {
        let px = (libm::floorf(center.0 + 0.5) as i32).clamp(bounds.x0, bounds.x1 - 1);
        let py = (libm::floorf(center.1 + 0.5) as i32).clamp(bounds.y0, bounds.y1 - 1);
        canvas.set_pixel(px, py, color);
        return;
    }
    let span_deg = (end_deg - start_deg).clamp(0.0, 360.0);
    let arc_len = radius * span_deg * (PI / 180.0);
    let steps = ((arc_len * 2.0) as i32).clamp(8, 64);
    let step_deg = span_deg / (steps as f32);

    let mut prev = {
        let r = start_deg * (PI / 180.0);
        (
            center.0 + radius * libm::cosf(r),
            center.1 + radius * libm::sinf(r),
        )
    };
    for i in 1..=steps {
        let deg = start_deg + (i as f32) * step_deg;
        let r = deg * (PI / 180.0);
        let cur = (
            center.0 + radius * libm::cosf(r),
            center.1 + radius * libm::sinf(r),
        );
        raster_segment(canvas, bounds, prev, cur, half_w, color);
        prev = cur;
    }
}
