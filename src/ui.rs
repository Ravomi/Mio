//! `#![no_std]` CPUI-style immediate-mode layout and widgets.
//!
//! Designed so the exact same UI code runs on:
//! - 128×64 1-bit OLED MCUs (u8g2 class, keypad/encoder focus navigation)
//! - 284×240 RGB565 SPI TFT MCUs (e.g. ESP32-C3 + ST7789)
//! - Linux MPU (`/dev/fb0` + `evdev`) and Desktop surfaces

use crate::IRect;
use crate::font::{BitmapFont, FONT_5X7};
use crate::pixel::Color;
use crate::surface::Canvas;

/// Color theme shared across monochrome and color targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub bg: Color,
    pub surface: Color,
    pub border: Color,
    pub text: Color,
    pub muted_text: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub bar_bg: Color,
    pub bar_fg: Color,
}

impl Theme {
    /// High-contrast 1-bit monochrome theme for u8g2-class OLEDs (SSD1306 / SH1106).
    pub const MONO: Self = Self {
        bg: Color::BLACK,
        surface: Color::BLACK,
        border: Color::WHITE,
        text: Color::WHITE,
        muted_text: Color::WHITE,
        accent: Color::WHITE,
        accent_text: Color::BLACK,
        bar_bg: Color::BLACK,
        bar_fg: Color::WHITE,
    };

    /// Modern dark color theme for RGB565 MCUs, Linux MPUs, and desktop windows.
    pub const DARK: Self = Self {
        bg: Color::from_hex(0x10131A),
        surface: Color::from_hex(0x1C222E),
        border: Color::from_hex(0x364154),
        text: Color::from_hex(0xEEF2F7),
        muted_text: Color::from_hex(0x9AA6B8),
        accent: Color::from_hex(0x3B82F6),
        accent_text: Color::WHITE,
        bar_bg: Color::from_hex(0x252D3D),
        bar_fg: Color::from_hex(0x22C55E),
    };
}

impl Default for Theme {
    fn default() -> Self {
        Self::DARK
    }
}

/// Immediate-mode per-frame input snapshot (unifies mouse, touch, keypad, and rotary encoder).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Input {
    /// Current pointer/touch position in physical pixels, if any.
    pub pointer: Option<(i32, i32)>,
    /// Pointer/touch is currently held down.
    pub pointer_down: bool,
    /// Pointer/touch was clicked/released this frame.
    pub pointer_clicked: bool,
    /// Confirm key / rotary encoder press this frame.
    pub confirm: bool,
}

/// Inline interaction result returned by widgets (CPUI immediate-mode style).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Response {
    pub rect: IRect,
    pub clicked: bool,
    pub focused: bool,
    pub hovered: bool,
}

impl Response {
    #[inline]
    pub const fn clicked(self) -> bool {
        self.clicked
    }

    #[inline]
    pub const fn focused(self) -> bool {
        self.focused
    }
}

/// Chained layout & appearance style (`Style::new().p(8).gap(4).bg(...)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub pad_x: i32,
    pub pad_y: i32,
    pub gap: i32,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub bg: Option<Color>,
    pub border: Option<Color>,
    pub fg: Option<Color>,
}

impl Style {
    #[inline]
    pub const fn new() -> Self {
        Self {
            pad_x: 0,
            pad_y: 0,
            gap: 0,
            width: None,
            height: None,
            bg: None,
            border: None,
            fg: None,
        }
    }

    #[inline]
    pub const fn p(mut self, pad: i32) -> Self {
        self.pad_x = pad;
        self.pad_y = pad;
        self
    }

    #[inline]
    pub const fn px(mut self, pad_x: i32) -> Self {
        self.pad_x = pad_x;
        self
    }

    #[inline]
    pub const fn py(mut self, pad_y: i32) -> Self {
        self.pad_y = pad_y;
        self
    }

    #[inline]
    pub const fn gap(mut self, gap: i32) -> Self {
        self.gap = gap;
        self
    }

    #[inline]
    pub const fn w(mut self, width: i32) -> Self {
        self.width = Some(width);
        self
    }

    #[inline]
    pub const fn h(mut self, height: i32) -> Self {
        self.height = Some(height);
        self
    }

    #[inline]
    pub const fn bg(mut self, color: Color) -> Self {
        self.bg = Some(color);
        self
    }

    #[inline]
    pub const fn border(mut self, color: Color) -> Self {
        self.border = Some(color);
        self
    }

    #[inline]
    pub const fn fg(mut self, color: Color) -> Self {
        self.fg = Some(color);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Col,
    Row,
}

/// Immediate-mode UI builder bound to a [`Canvas`] (strip, OLED page, or full surface).
pub struct Ui<'a, C: Canvas + ?Sized> {
    canvas: &'a mut C,
    bounds: IRect,
    cursor_x: i32,
    cursor_y: i32,
    direction: Direction,
    gap: i32,
    has_child: bool,
    theme: Theme,
    input: Input,
    focus_index: usize,
    focus_cursor: usize,
}

impl<'a, C: Canvas + ?Sized> Ui<'a, C> {
    /// Creates a root UI context covering `screen` (vertical column layout by default).
    pub fn new(canvas: &'a mut C, screen: IRect, theme: Theme, input: Input) -> Self {
        Self {
            canvas,
            bounds: screen,
            cursor_x: screen.x0,
            cursor_y: screen.y0,
            direction: Direction::Col,
            gap: 0,
            has_child: false,
            theme,
            input,
            focus_index: 0,
            focus_cursor: 0,
        }
    }

    /// Sets the currently focused interactive widget index (for keypad/encoder navigation).
    #[inline]
    pub fn with_focus(mut self, focus_index: usize) -> Self {
        self.focus_index = focus_index;
        self
    }

    /// Current theme.
    #[inline]
    pub const fn theme(&self) -> Theme {
        self.theme
    }

    /// Total interactive widgets visited so far (useful for wrapping rotary encoder focus).
    #[inline]
    pub const fn focusable_count(&self) -> usize {
        self.focus_cursor
    }

    /// Remaining layout area inside this container.
    #[inline]
    pub fn available_rect(&self) -> IRect {
        match self.direction {
            Direction::Col => IRect {
                x0: self.cursor_x,
                y0: self.cursor_y,
                x1: self.bounds.x1,
                y1: self.bounds.y1,
            },
            Direction::Row => IRect {
                x0: self.cursor_x,
                y0: self.cursor_y,
                x1: self.bounds.x1,
                y1: self.bounds.y1,
            },
        }
    }

    fn alloc_rect(&mut self, w: i32, h: i32) -> IRect {
        if self.has_child {
            match self.direction {
                Direction::Col => self.cursor_y = self.cursor_y.saturating_add(self.gap),
                Direction::Row => self.cursor_x = self.cursor_x.saturating_add(self.gap),
            }
        }
        let rect = IRect::new(self.cursor_x, self.cursor_y, w.max(0), h.max(0));
        match self.direction {
            Direction::Col => self.cursor_y = rect.y1,
            Direction::Row => self.cursor_x = rect.x1,
        }
        self.has_child = true;
        rect
    }

    fn container(
        &mut self,
        direction: Direction,
        style: Style,
        f: impl FnOnce(&mut Ui<'_, C>),
    ) -> IRect {
        let avail = self.available_rect();
        let w = style.width.unwrap_or_else(|| avail.width());
        let h = style.height.unwrap_or_else(|| avail.height());
        let outer = self.alloc_rect(w, h);

        if let Some(bg) = style.bg {
            self.canvas.fill_rect(outer, bg);
        }
        if let Some(border) = style.border {
            self.canvas.stroke_rect(outer, 1, border);
        }

        let inner = IRect {
            x0: outer.x0 + style.pad_x,
            y0: outer.y0 + style.pad_y,
            x1: (outer.x1 - style.pad_x).max(outer.x0 + style.pad_x),
            y1: (outer.y1 - style.pad_y).max(outer.y0 + style.pad_y),
        };

        let mut child = Ui {
            canvas: self.canvas,
            bounds: inner,
            cursor_x: inner.x0,
            cursor_y: inner.y0,
            direction,
            gap: style.gap,
            has_child: false,
            theme: self.theme,
            input: self.input,
            focus_index: self.focus_index,
            focus_cursor: self.focus_cursor,
        };
        f(&mut child);
        self.focus_cursor = child.focus_cursor;
        outer
    }

    /// Vertical stack container (CPUI `col`).
    pub fn col(&mut self, style: Style, f: impl FnOnce(&mut Ui<'_, C>)) -> IRect {
        self.container(Direction::Col, style, f)
    }

    /// Horizontal stack container (CPUI `row`).
    pub fn row(&mut self, style: Style, f: impl FnOnce(&mut Ui<'_, C>)) -> IRect {
        self.container(Direction::Row, style, f)
    }

    /// Advances layout cursor by `size` pixels along the current axis.
    pub fn spacer(&mut self, size: i32) {
        if size <= 0 {
            return;
        }
        match self.direction {
            Direction::Col => self.cursor_y = self.cursor_y.saturating_add(size),
            Direction::Row => self.cursor_x = self.cursor_x.saturating_add(size),
        }
    }

    /// Renders a text label using the built-in 5×7 font.
    pub fn label(&mut self, text: &str) -> Response {
        self.label_with(text, Style::new())
    }

    /// Renders a styled text label.
    pub fn label_with(&mut self, text: &str, style: Style) -> Response {
        let (tw, th) = FONT_5X7.measure_str(text);
        let w = style.width.unwrap_or(tw + style.pad_x * 2);
        let h = style.height.unwrap_or(th + style.pad_y * 2);
        let rect = self.alloc_rect(w, h);
        if let Some(bg) = style.bg {
            self.canvas.fill_rect(rect, bg);
        }
        let fg = style.fg.unwrap_or(self.theme.text);
        FONT_5X7.draw_str(
            self.canvas,
            rect.x0 + style.pad_x,
            rect.y0 + style.pad_y,
            text,
            fg,
            style.bg,
        );
        Response {
            rect,
            ..Response::default()
        }
    }

    /// Renders an opaque horizontal progress bar compatible with [`IRect::bar_damage`].
    pub fn bar(&mut self, width: i32, height: i32, filled_px: u32) -> Response {
        let rect = self.alloc_rect(width, height);
        self.canvas
            .draw_bar(rect, filled_px, self.theme.bar_fg, self.theme.bar_bg);
        Response {
            rect,
            ..Response::default()
        }
    }

    /// Renders a styled opaque horizontal progress bar (optionally with a 1px outer frame).
    pub fn bar_framed(&mut self, width: i32, height: i32, filled_px: u32, border: Color) -> Response {
        let outer = self.alloc_rect(width, height);
        self.canvas.stroke_rect(outer, 1, border);
        let inner = IRect {
            x0: outer.x0 + 1,
            y0: outer.y0 + 1,
            x1: (outer.x1 - 1).max(outer.x0 + 1),
            y1: (outer.y1 - 1).max(outer.y0 + 1),
        };
        self.canvas
            .draw_bar(inner, filled_px, self.theme.bar_fg, self.theme.bar_bg);
        Response {
            rect: inner,
            ..Response::default()
        }
    }

    /// Interactive button returning inline [`Response`] (`clicked()`, `focused()`).
    pub fn button(&mut self, text: &str, style: Style) -> Response {
        let (tw, th) = FONT_5X7.measure_str(text);
        let pad_x = if style.pad_x == 0 { 4 } else { style.pad_x };
        let pad_y = if style.pad_y == 0 { 2 } else { style.pad_y };
        let w = style.width.unwrap_or(tw + pad_x * 2);
        let h = style.height.unwrap_or(th + pad_y * 2);
        let rect = self.alloc_rect(w, h);

        let my_idx = self.focus_cursor;
        self.focus_cursor += 1;

        let hovered = self
            .input
            .pointer
            .is_some_and(|(px, py)| rect.contains(px, py));
        let focused = my_idx == self.focus_index;
        let clicked = (hovered && self.input.pointer_clicked) || (focused && self.input.confirm);

        let bg = if focused || hovered {
            self.theme.accent
        } else {
            style.bg.unwrap_or(self.theme.surface)
        };
        let fg = if focused || hovered {
            self.theme.accent_text
        } else {
            style.fg.unwrap_or(self.theme.text)
        };
        let border = style.border.unwrap_or(self.theme.border);

        self.canvas.fill_rect(rect, bg);
        self.canvas.stroke_rect(rect, 1, border);

        let text_x = rect.x0 + (rect.width() - tw) / 2;
        let text_y = rect.y0 + (rect.height() - th) / 2;
        FONT_5X7.draw_str(self.canvas, text_x, text_y, text, fg, None);

        Response {
            rect,
            clicked,
            focused,
            hovered,
        }
    }

    /// Compact virtualized scrollable list (only draws rows visible in the viewport).
    ///
    /// Returns the index of a clicked item (if pointer clicked inside a visible row)
    /// along with the overall list [`Response`].
    pub fn list(
        &mut self,
        items: &[&str],
        scroll_offset: usize,
        selected: usize,
        visible_rows: usize,
        item_height: i32,
        width: Option<i32>,
    ) -> (Response, Option<usize>) {
        let avail = self.available_rect();
        let w = width.unwrap_or_else(|| avail.width());
        let h = (visible_rows as i32) * item_height;
        let rect = self.alloc_rect(w, h);

        self.canvas.fill_rect(rect, self.theme.surface);
        self.canvas.stroke_rect(rect, 1, self.theme.border);

        let mut clicked_item = None;
        let clip = self.canvas.clip_rect();
        for row in 0..visible_rows {
            let idx = scroll_offset + row;
            if idx >= items.len() {
                break;
            }
            let row_rect = IRect::new(rect.x0 + 1, rect.y0 + 1 + (row as i32) * item_height, w - 2, item_height - 1);
            if self.input.pointer_clicked
                && self
                    .input
                    .pointer
                    .is_some_and(|(px, py)| row_rect.contains(px, py))
            {
                clicked_item = Some(idx);
            }
            // Skip drawing rows outside the current strip/page clip rect.
            if row_rect.intersect(clip).is_empty() {
                continue;
            }
            let is_sel = idx == selected;
            let (bg, fg) = if is_sel {
                (self.theme.accent, self.theme.accent_text)
            } else {
                (self.theme.surface, self.theme.text)
            };
            self.canvas.fill_rect(row_rect, bg);
            let ty = row_rect.y0 + (row_rect.height() - FONT_5X7.glyph_height()).max(0) / 2;
            FONT_5X7.draw_str(self.canvas, row_rect.x0 + 3, ty, items[idx], fg, None);
        }

        (
            Response {
                rect,
                clicked: clicked_item.is_some(),
                focused: false,
                hovered: false,
            },
            clicked_item,
        )
    }
}
