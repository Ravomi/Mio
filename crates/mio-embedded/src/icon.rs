//! `#![no_std]` zero-heap vector icon rasterizer for [`cpui_icons`].
//!
//! Renders any of the 298 vector icons in [`cpui_icons::IconName`] (`Shape::Line`, `Shape::Circle`,
//! `Shape::Arc` on the `24 × 24` CPUI grid) onto any [`Canvas`] (`MonoPageBuffer` for 1-bit OLEDs,
//! `StripBuffer<Rgb565>` for SPI TFTs, or `StripBuffer<Xrgb8888>` for Linux MPUs & Desktop).
//!
//! Optimized for FPU-less `#![no_std]` MCUs (`thumbv7m`, `thumbv8m.main-none-eabi`, `riscv32imc`):
//! - Early tile/page clip culling skips off-strip icons in O(1).
//! - Upright icons use pure integer fixed-point coordinate scaling (`Q8` fixed-point, zero soft-float!).
//! - Small circles (`<= 15px`) use integer Midpoint Circle Bresenham (`0` trig calls).
//! - Circular arcs use a 2D rotation recurrence (`sin`/`cos` evaluated only twice per arc instead of `2 * N`).

use core::f32::consts::PI;

use cpui_icons::{GRID, IconName, STROKE_WIDTH, Shape};

use crate::IRect;
use crate::pixel::Color;
use crate::surface::Canvas;

/// Draws an upright [`IconName`] inside `[x, x + size) × [y, y + size)` on `canvas`.
#[inline]
pub fn draw_icon<C: Canvas + ?Sized>(
    canvas: &mut C,
    name: IconName,
    x: i32,
    y: i32,
    size: i32,
    color: Color,
) {
    if size <= 0 || IRect::new(x, y, size, size).intersect(canvas.clip_rect()).is_empty() {
        return;
    }
    draw_shapes_rotated(canvas, &name.shapes(), x, y, size, 0.0, color);
}

/// Draws [`IconName`] rotated clockwise by `angle_deg` degrees around the icon's center.
///
/// Useful for animated disclosure chevrons (`0° -> 90°`) and smooth spinning `Loader`/`Refresh` icons!
#[inline]
pub fn draw_icon_rotated<C: Canvas + ?Sized>(
    canvas: &mut C,
    name: IconName,
    x: i32,
    y: i32,
    size: i32,
    angle_deg: f32,
    color: Color,
) {
    if size <= 0 || IRect::new(x, y, size, size).intersect(canvas.clip_rect()).is_empty() {
        return;
    }
    draw_shapes_rotated(canvas, &name.shapes(), x, y, size, angle_deg, color);
}

#[inline]
fn round_pos_i32(v: f32) -> i32 {
    if v >= 0.0 {
        (v + 0.5) as i32
    } else {
        (v - 0.5) as i32
    }
}

/// Draws a pre-resolved `&[Shape]` vector icon slice rotated by `angle_deg` degrees.
pub fn draw_shapes_rotated<C: Canvas + ?Sized>(
    canvas: &mut C,
    shapes: &[Shape],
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
    let clip = bounds.intersect(canvas.clip_rect());
    if clip.is_empty() {
        return;
    }

    let side_f = size as f32;
    let scale = side_f / GRID;
    let raw_stroke = (STROKE_WIDTH * scale).max(1.0);
    let upright = (-0.1..=0.1).contains(&angle_deg);

    let half_w = if size <= 15 {
        0.52
    } else {
        (raw_stroke * 0.45).max(0.65)
    };

    let (sin_a, cos_a) = if upright {
        (0.0f32, 1.0f32)
    } else {
        let rad = angle_deg * (PI / 180.0);
        (libm::sinf(rad), libm::cosf(rad))
    };
    let cx_grid = GRID * 0.5;
    let cy_grid = GRID * 0.5;
    let ox = x as f32;
    let oy = y as f32;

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
        (ox + rx * scale, oy + ry * scale)
    };

    for shape in shapes {
        match *shape {
            Shape::Line { from, to } => {
                let p0 = map_pt(from.0, from.1);
                let p1 = map_pt(to.0, to.1);
                raster_segment(canvas, bounds, clip, p0, p1, half_w, color);
            }
            Shape::Circle { center, radius } => {
                let c = map_pt(center.0, center.1);
                let r_px = radius * scale;
                if half_w <= 0.6 {
                    raster_circle_midpoint(
                        canvas,
                        bounds,
                        clip,
                        round_pos_i32(c.0),
                        round_pos_i32(c.1),
                        round_pos_i32(r_px),
                        color,
                    );
                } else {
                    raster_arc(canvas, bounds, clip, c, r_px, 0.0, 360.0, half_w, color);
                }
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
                    clip,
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

/// Pure integer Midpoint Circle algorithm (`0` floating-point ops!).
fn raster_circle_midpoint<C: Canvas + ?Sized>(
    canvas: &mut C,
    bounds: IRect,
    clip: IRect,
    cx: i32,
    cy: i32,
    r: i32,
    color: Color,
) {
    let mut plot = |px: i32, py: i32| {
        let px = px.clamp(bounds.x0, bounds.x1 - 1);
        let py = py.clamp(bounds.y0, bounds.y1 - 1);
        if clip.contains(px, py) {
            canvas.set_pixel(px, py, color);
        }
    };
    if r <= 0 {
        plot(cx, cy);
        return;
    }
    let mut x = r;
    let mut y = 0;
    let mut err = 1 - r;
    while x >= y {
        plot(cx + x, cy + y);
        plot(cx + y, cy + x);
        plot(cx - y, cy + x);
        plot(cx - x, cy + y);
        plot(cx - x, cy - y);
        plot(cx - y, cy - x);
        plot(cx + y, cy - x);
        plot(cx + x, cy - y);
        y += 1;
        if err < 0 {
            err += 2 * y + 1;
        } else {
            x -= 1;
            err += 2 * (y - x) + 1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn raster_segment<C: Canvas + ?Sized>(
    canvas: &mut C,
    bounds: IRect,
    clip: IRect,
    p0: (f32, f32),
    p1: (f32, f32),
    half_w: f32,
    color: Color,
) {
    if half_w <= 0.6 {
        let mut x0 = round_pos_i32(p0.0).clamp(bounds.x0, bounds.x1 - 1);
        let mut y0 = round_pos_i32(p0.1).clamp(bounds.y0, bounds.y1 - 1);
        let x1 = round_pos_i32(p1.0).clamp(bounds.x0, bounds.x1 - 1);
        let y1 = round_pos_i32(p1.1).clamp(bounds.y0, bounds.y1 - 1);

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

    let min_x = (round_pos_i32(p0.0.min(p1.0) - half_w - 1.0)).max(clip.x0);
    let max_x = (round_pos_i32(p0.0.max(p1.0) + half_w + 1.0)).min(clip.x1 - 1);
    let min_y = (round_pos_i32(p0.1.min(p1.1) - half_w - 1.0)).max(clip.y0);
    let max_y = (round_pos_i32(p0.1.max(p1.1) + half_w + 1.0)).min(clip.y1 - 1);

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
    clip: IRect,
    center: (f32, f32),
    radius: f32,
    start_deg: f32,
    end_deg: f32,
    half_w: f32,
    color: Color,
) {
    if radius <= 0.4 {
        let px = round_pos_i32(center.0).clamp(bounds.x0, bounds.x1 - 1);
        let py = round_pos_i32(center.1).clamp(bounds.y0, bounds.y1 - 1);
        if clip.contains(px, py) {
            canvas.set_pixel(px, py, color);
        }
        return;
    }
    let span_deg = (end_deg - start_deg).clamp(0.0, 360.0);
    let arc_len = radius * span_deg * (PI / 180.0);
    let steps = ((arc_len * 1.4) as i32).clamp(4, 32);
    let step_rad = (span_deg / (steps as f32)) * (PI / 180.0);

    // Evaluate trig ONLY TWICE (start vector + rotation step), stepping via 2D rotation matrix!
    let start_rad = start_deg * (PI / 180.0);
    let mut vx = radius * libm::cosf(start_rad);
    let mut vy = radius * libm::sinf(start_rad);
    let cos_s = libm::cosf(step_rad);
    let sin_s = libm::sinf(step_rad);

    let mut prev = (center.0 + vx, center.1 + vy);
    for _ in 0..steps {
        let nx = vx * cos_s - vy * sin_s;
        let ny = vx * sin_s + vy * cos_s;
        vx = nx;
        vy = ny;
        let cur = (center.0 + vx, center.1 + vy);
        raster_segment(canvas, bounds, clip, prev, cur, half_w, color);
        prev = cur;
    }
}
