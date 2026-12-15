//! `#![no_std]` CPUI-style immediate-mode layout and component library.
//!
//! Brings the core ergonomic API and component catalog of [CPUI](https://cpui.io/zh-cn/components/)
//! (`App`, `Ui`, `Style::column()/row()`, `heading`, `label`, `badge`, `alert`, `button`,
//! `button_variant`, `switch`, `checkbox`, `radio`, `toggle`, `tabs`, `segmented`, `slider`,
//! `number_input`, `progress`, `bar`, `spinner`, `steps`, `kbd`, `card`, `divider`, `table`,
//! `list`, `canvas_area`) to `#![no_std]` zero-heap targets:
//! - 128×64 1-bit OLED MCUs (SSD1306 / SH1106 / CH1116, 128 B stack page buffer)
//! - 284×240 RGB565 SPI TFT MCUs (ST7789, 2,272 B 4-line strip buffer)
//! - Linux MPU (`/dev/fb0` + `evdev`) and Desktop OS simulator windows (`winit` + `softbuffer`)

use core::ops::RangeInclusive;

use crate::IRect;
use crate::font::{BitmapFont, FONT_5X7};
use crate::pixel::Color;
use crate::surface::Canvas;
use crate::text::FixedText;

/// Application trait mirroring upstream `cpui::App`, generic over any [`Canvas`] surface.
pub trait App {
    /// Declares and renders the immediate-mode interface for the current strip, page, or frame.
    fn ui<C: Canvas + ?Sized>(&mut self, ui: &mut Ui<'_, C>);
}

/// Semantic status tone for [`Ui::badge`] and [`Ui::alert`] (matches `cpui::Tone`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Tone {
    #[default]
    Neutral,
    Info,
    Success,
    Warning,
    Danger,
}

/// Visual prominence variant for [`Ui::button_variant`] (matches `cpui::ButtonVariant`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ButtonVariant {
    Primary,
    #[default]
    Secondary,
    Outline,
    Ghost,
    Danger,
}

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
    pub warning: Color,
    pub danger: Color,
}

impl Theme {
    /// High-contrast 1-bit monochrome theme for u8g2-class OLEDs (SSD1306 / SH1106 / CH1116).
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
        warning: Color::WHITE,
        danger: Color::WHITE,
    };

    /// Inverted daylight monochrome theme (black ink on white background).
    pub const MONO_LIGHT: Self = Self {
        bg: Color::WHITE,
        surface: Color::WHITE,
        border: Color::BLACK,
        text: Color::BLACK,
        muted_text: Color::BLACK,
        accent: Color::BLACK,
        accent_text: Color::WHITE,
        bar_bg: Color::WHITE,
        bar_fg: Color::BLACK,
        warning: Color::BLACK,
        danger: Color::BLACK,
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
        warning: Color::from_hex(0xF59E0B),
        danger: Color::from_hex(0xEF4444),
    };

    /// Resolves `(bg, fg, border)` colors for a semantic [`Tone`].
    pub const fn tone_colors(&self, tone: Tone) -> (Color, Color, Color) {
        let is_mono = self.bg.r == self.bg.g && self.bg.g == self.bg.b && (self.bg.r == 0 || self.bg.r == 255)
            && self.accent.r == self.text.r;
        if is_mono {
            return match tone {
                Tone::Neutral | Tone::Info => (self.surface, self.text, self.border),
                Tone::Success | Tone::Warning | Tone::Danger => {
                    (self.accent, self.accent_text, self.border)
                }
            };
        }
        match tone {
            Tone::Neutral => (self.surface, self.text, self.border),
            Tone::Info => (Color::from_hex(0x1E3A5F), Color::from_hex(0x93C5FD), self.accent),
            Tone::Success => (Color::from_hex(0x143824), Color::from_hex(0x86EFAC), self.bar_fg),
            Tone::Warning => (Color::from_hex(0x3B2A11), Color::from_hex(0xFDE68A), self.warning),
            Tone::Danger => (Color::from_hex(0x3F181C), Color::from_hex(0xFCA5A5), self.danger),
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::DARK
    }
}

/// Immediate-mode per-frame input snapshot (unifies mouse, touch, keypad, and rotary encoder).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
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
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Response {
    pub rect: IRect,
    pub clicked: bool,
    pub changed: bool,
    pub focused: bool,
    pub hovered: bool,
}

impl Response {
    #[inline]
    pub const fn clicked(self) -> bool {
        self.clicked
    }

    #[inline]
    pub const fn changed(self) -> bool {
        self.changed
    }

    #[inline]
    pub const fn focused(self) -> bool {
        self.focused
    }
}

/// Layout axis direction for [`Style::column`] / [`Style::row`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Axis {
    #[default]
    Col,
    Row,
}

/// Chained layout & appearance style (`Style::column().p(8).gap(4).bg(...)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub axis: Axis,
    pub pad_x: i32,
    pub pad_y: i32,
    pub gap: i32,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub bg: Option<Color>,
    pub border: Option<Color>,
    pub fg: Option<Color>,
    pub rounded: u8,
}

impl Style {
    #[inline]
    pub const fn new() -> Self {
        Self {
            axis: Axis::Col,
            pad_x: 0,
            pad_y: 0,
            gap: 0,
            width: None,
            height: None,
            bg: None,
            border: None,
            fg: None,
            rounded: 0,
        }
    }

    /// Vertical column container style (matches `cpui::Style::column()`).
    #[inline]
    pub const fn column() -> Self {
        Self::new()
    }

    /// Horizontal row container style (matches `cpui::Style::row()`).
    #[inline]
    pub const fn row() -> Self {
        let mut s = Self::new();
        s.axis = Axis::Row;
        s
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

    /// Pixel chamfer corner radius (`0` = sharp, `>= 1` = crisp 1px pixel-art rounded corners).
    #[inline]
    pub const fn rounded(mut self, radius: u8) -> Self {
        self.rounded = radius;
        self
    }
}

/// Immediate-mode UI builder bound to a [`Canvas`] (strip, OLED page, or full surface).
pub struct Ui<'a, C: Canvas + ?Sized> {
    canvas: &'a mut C,
    bounds: IRect,
    cursor_x: i32,
    cursor_y: i32,
    direction: Axis,
    gap: i32,
    has_child: bool,
    theme: Theme,
    input: Input,
    focus_index: usize,
    focus_cursor: usize,
    adjust_delta: i32,
}

impl<'a, C: Canvas + ?Sized> Ui<'a, C> {
    /// Creates a root UI context covering `screen` (vertical column layout by default).
    pub fn new(canvas: &'a mut C, screen: IRect, theme: Theme, input: Input) -> Self {
        Self {
            canvas,
            bounds: screen,
            cursor_x: screen.x0,
            cursor_y: screen.y0,
            direction: Axis::Col,
            gap: 0,
            has_child: false,
            theme,
            input,
            focus_index: 0,
            focus_cursor: 0,
            adjust_delta: 0,
        }
    }

    /// Sets the currently focused interactive widget index (for keypad/encoder navigation).
    #[inline]
    pub fn with_focus(mut self, focus_index: usize) -> Self {
        self.focus_index = focus_index;
        self
    }

    /// Attaches an encoder/arrow value adjustment delta for focused sliders & steppers.
    #[inline]
    pub fn with_adjust(mut self, delta: i32) -> Self {
        self.adjust_delta = delta;
        self
    }

    /// Current theme.
    #[inline]
    pub const fn theme(&self) -> Theme {
        self.theme
    }

    /// Underlying canvas reference.
    #[inline]
    pub fn canvas_mut(&mut self) -> &mut C {
        self.canvas
    }

    /// Total interactive widgets visited so far (useful for wrapping rotary encoder focus).
    #[inline]
    pub const fn focusable_count(&self) -> usize {
        self.focus_cursor
    }

    /// Remaining layout area inside this container.
    #[inline]
    pub const fn available_rect(&self) -> IRect {
        IRect {
            x0: self.cursor_x,
            y0: self.cursor_y,
            x1: self.bounds.x1,
            y1: self.bounds.y1,
        }
    }

    fn alloc_rect(&mut self, w: i32, h: i32) -> IRect {
        if self.has_child {
            match self.direction {
                Axis::Col => self.cursor_y = self.cursor_y.saturating_add(self.gap),
                Axis::Row => self.cursor_x = self.cursor_x.saturating_add(self.gap),
            }
        }
        let rect = IRect::new(self.cursor_x, self.cursor_y, w.max(0), h.max(0));
        match self.direction {
            Axis::Col => self.cursor_y = rect.y1,
            Axis::Row => self.cursor_x = rect.x1,
        }
        self.has_child = true;
        rect
    }

    fn paint_box(&mut self, rect: IRect, bg: Option<Color>, border: Option<Color>, rounded: u8) {
        if rect.is_empty() {
            return;
        }
        if rounded == 0 || rect.width() < 4 || rect.height() < 4 {
            if let Some(bg_c) = bg {
                self.canvas.fill_rect(rect, bg_c);
            }
            if let Some(bd_c) = border {
                self.canvas.stroke_rect(rect, 1, bd_c);
            }
        } else {
            // Crisp 1px chamfered rounded box (looks sharp on both 1-bit OLED and RGB565)
            if let Some(bg_c) = bg {
                self.canvas.fill_rect(
                    IRect::new(rect.x0 + 1, rect.y0, rect.width() - 2, rect.height()),
                    bg_c,
                );
                self.canvas.fill_rect(
                    IRect::new(rect.x0, rect.y0 + 1, rect.width(), rect.height() - 2),
                    bg_c,
                );
            }
            if let Some(bd_c) = border {
                self.canvas
                    .draw_hline(rect.x0 + 1, rect.y0, rect.width() - 2, bd_c);
                self.canvas
                    .draw_hline(rect.x0 + 1, rect.y1 - 1, rect.width() - 2, bd_c);
                self.canvas
                    .draw_vline(rect.x0, rect.y0 + 1, rect.height() - 2, bd_c);
                self.canvas
                    .draw_vline(rect.x1 - 1, rect.y0 + 1, rect.height() - 2, bd_c);
            }
        }
    }

    fn build_container(
        &mut self,
        direction: Axis,
        style: Style,
        f: impl FnOnce(&mut Ui<'_, C>),
    ) -> IRect {
        let avail = self.available_rect();
        let w = style.width.unwrap_or_else(|| avail.width());
        let h = style.height.unwrap_or_else(|| avail.height());
        let outer = self.alloc_rect(w, h);

        self.paint_box(outer, style.bg, style.border, style.rounded);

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
            adjust_delta: self.adjust_delta,
        };
        f(&mut child);
        self.focus_cursor = child.focus_cursor;
        outer
    }

    /// Generic container using `style.axis` (`Style::column()` or `Style::row()`, matches `cpui`).
    pub fn container(&mut self, style: Style, f: impl FnOnce(&mut Ui<'_, C>)) -> IRect {
        self.build_container(style.axis, style, f)
    }

    /// Vertical stack container (`col`).
    pub fn col(&mut self, style: Style, f: impl FnOnce(&mut Ui<'_, C>)) -> IRect {
        self.build_container(Axis::Col, style, f)
    }

    /// Horizontal stack container (`row`).
    pub fn row(&mut self, style: Style, f: impl FnOnce(&mut Ui<'_, C>)) -> IRect {
        self.build_container(Axis::Row, style, f)
    }

    /// Elevated surface card container (`surface` fill + `1px` border + padding).
    pub fn card(&mut self, style: Style, f: impl FnOnce(&mut Ui<'_, C>)) -> IRect {
        let s = Style {
            bg: Some(style.bg.unwrap_or(self.theme.surface)),
            border: Some(style.border.unwrap_or(self.theme.border)),
            pad_x: if style.pad_x == 0 { 6 } else { style.pad_x },
            pad_y: if style.pad_y == 0 { 5 } else { style.pad_y },
            gap: if style.gap == 0 { 4 } else { style.gap },
            ..style
        };
        self.build_container(s.axis, s, f)
    }

    /// Advances layout cursor by `size` pixels along the current axis.
    pub fn spacer(&mut self, size: i32) {
        if size <= 0 {
            return;
        }
        match self.direction {
            Axis::Col => self.cursor_y = self.cursor_y.saturating_add(size),
            Axis::Row => self.cursor_x = self.cursor_x.saturating_add(size),
        }
    }

    /// Draws a 1-pixel separator line spanning the available cross-axis dimension.
    pub fn divider(&mut self) -> IRect {
        let avail = self.available_rect();
        let rect = match self.direction {
            Axis::Col => self.alloc_rect(avail.width(), 1),
            Axis::Row => self.alloc_rect(1, avail.height()),
        };
        self.canvas.fill_rect(rect, self.theme.border);
        rect
    }

    /// Emphasized section heading with subtle accent underline bar (matches `cpui::Ui::heading`).
    pub fn heading(&mut self, text: &str) -> Response {
        let (tw, th) = FONT_5X7.measure_str(text);
        let rect = self.alloc_rect(tw, th + 3);
        // Faux-bold double strike offset by 1px on wide displays, crisp single strike + underline on OLED
        FONT_5X7.draw_str(self.canvas, rect.x0, rect.y0, text, self.theme.text, None);
        self.canvas
            .draw_hline(rect.x0, rect.y0 + th + 1, tw.min(24), self.theme.accent);
        Response {
            rect,
            ..Response::default()
        }
    }

    /// Renders a text label using the built-in 5×7 font.
    pub fn label(&mut self, text: &str) -> Response {
        self.label_with(text, Style::new())
    }

    /// Secondary muted text label.
    pub fn muted(&mut self, text: &str) -> Response {
        self.label_with(text, Style::new().fg(self.theme.muted_text))
    }

    /// Renders a styled text label.
    pub fn label_with(&mut self, text: &str, style: Style) -> Response {
        let (tw, th) = FONT_5X7.measure_str(text);
        let w = style.width.unwrap_or(tw + style.pad_x * 2);
        let h = style.height.unwrap_or(th + style.pad_y * 2);
        let rect = self.alloc_rect(w, h);
        self.paint_box(rect, style.bg, style.border, style.rounded);
        let fg = style.fg.unwrap_or(self.theme.text);
        FONT_5X7.draw_str(
            self.canvas,
            rect.x0 + style.pad_x,
            rect.y0 + style.pad_y,
            text,
            fg,
            None,
        );
        Response {
            rect,
            ..Response::default()
        }
    }

    /// Semantic pill/chip status badge (matches `cpui::Badge` + `cpui::Tone`).
    pub fn badge(&mut self, text: &str, tone: Tone) -> Response {
        let (tw, th) = FONT_5X7.measure_str(text);
        let (bg, fg, border) = self.theme.tone_colors(tone);
        let rect = self.alloc_rect(tw + 8, th + 4);
        self.paint_box(rect, Some(bg), Some(border), 1);
        FONT_5X7.draw_str(self.canvas, rect.x0 + 4, rect.y0 + 2, text, fg, None);
        Response {
            rect,
            ..Response::default()
        }
    }

    /// Keycap shortcut indicator (`[UP]`, `[OK]`, `[TAB]`, matches `cpui::Kbd`).
    pub fn kbd(&mut self, key: &str) -> Response {
        let (tw, th) = FONT_5X7.measure_str(key);
        let rect = self.alloc_rect(tw + 6, th + 4);
        self.canvas.fill_rect(rect, self.theme.surface);
        self.canvas.stroke_rect(rect, 1, self.theme.border);
        FONT_5X7.draw_str(
            self.canvas,
            rect.x0 + 3,
            rect.y0 + 2,
            key,
            self.theme.muted_text,
            None,
        );
        Response {
            rect,
            ..Response::default()
        }
    }

    /// Callout alert banner with left accent stripe (matches `cpui::Alert`).
    pub fn alert(&mut self, tone: Tone, title: &str, message: &str) -> IRect {
        let (bg, fg, border) = self.theme.tone_colors(tone);
        let avail_w = self.available_rect().width();
        let has_msg = !message.is_empty();
        let h = if has_msg { 24 } else { 13 };
        let rect = self.alloc_rect(avail_w, h);
        self.canvas.fill_rect(rect, bg);
        self.canvas.stroke_rect(rect, 1, border);
        self.canvas
            .fill_rect(IRect::new(rect.x0, rect.y0, 3, rect.height()), border);
        FONT_5X7.draw_str(self.canvas, rect.x0 + 6, rect.y0 + 3, title, fg, None);
        if has_msg {
            FONT_5X7.draw_str(
                self.canvas,
                rect.x0 + 6,
                rect.y0 + 13,
                message,
                self.theme.text,
                None,
            );
        }
        rect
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

    /// Renders a 1px-framed opaque horizontal progress bar compatible with [`IRect::bar_damage`].
    pub fn bar_framed(
        &mut self,
        width: i32,
        height: i32,
        filled_px: u32,
        border: Color,
    ) -> Response {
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

    /// Percentage progress component (`0..=100`, matches `cpui::Progress`).
    pub fn progress(&mut self, width: i32, height: i32, percent: u8) -> Response {
        let pct = percent.min(100) as i32;
        let inner_w = (width - 2).max(0);
        let filled = ((inner_w * pct) / 100).max(0) as u32;
        self.bar_framed(width, height, filled, self.theme.border)
    }

    fn next_focus_hit(&mut self, rect: IRect) -> (bool, bool, bool) {
        let my_idx = self.focus_cursor;
        self.focus_cursor += 1;
        let hovered = self
            .input
            .pointer
            .is_some_and(|(px, py)| rect.contains(px, py));
        let focused = my_idx == self.focus_index;
        let clicked = (hovered && self.input.pointer_clicked) || (focused && self.input.confirm);
        (focused, hovered, clicked)
    }

    /// Interactive button returning inline [`Response`] (`clicked()`, `focused()`).
    pub fn button(&mut self, text: &str, style: Style) -> Response {
        self.button_variant(text, ButtonVariant::Secondary, style)
    }

    /// Interactive button with semantic [`ButtonVariant`] (`Primary`, `Secondary`, `Outline`, `Ghost`, `Danger`).
    pub fn button_variant(
        &mut self,
        text: &str,
        variant: ButtonVariant,
        style: Style,
    ) -> Response {
        let (tw, th) = FONT_5X7.measure_str(text);
        let pad_x = if style.pad_x == 0 { 4 } else { style.pad_x };
        let pad_y = if style.pad_y == 0 { 2 } else { style.pad_y };
        let w = style.width.unwrap_or(tw + pad_x * 2);
        let h = style.height.unwrap_or(th + pad_y * 2);
        let rect = self.alloc_rect(w, h);

        let (focused, hovered, clicked) = self.next_focus_hit(rect);

        let (base_bg, base_fg, base_bd) = match variant {
            ButtonVariant::Primary => (
                Some(self.theme.accent),
                self.theme.accent_text,
                Some(self.theme.accent),
            ),
            ButtonVariant::Secondary => (
                Some(style.bg.unwrap_or(self.theme.surface)),
                style.fg.unwrap_or(self.theme.text),
                Some(style.border.unwrap_or(self.theme.border)),
            ),
            ButtonVariant::Outline => (
                Some(self.theme.bg),
                style.fg.unwrap_or(self.theme.text),
                Some(style.border.unwrap_or(self.theme.border)),
            ),
            ButtonVariant::Ghost => (None, style.fg.unwrap_or(self.theme.text), None),
            ButtonVariant::Danger => (
                Some(self.theme.danger),
                Color::WHITE,
                Some(self.theme.danger),
            ),
        };

        let (bg, fg, border) = if focused || hovered {
            (
                Some(self.theme.accent),
                self.theme.accent_text,
                Some(self.theme.border),
            )
        } else {
            (base_bg, base_fg, base_bd)
        };

        self.paint_box(rect, bg, border, style.rounded);

        let text_x = rect.x0 + (rect.width() - tw) / 2;
        let text_y = rect.y0 + (rect.height() - th) / 2;
        FONT_5X7.draw_str(self.canvas, text_x, text_y, text, fg, None);

        Response {
            rect,
            clicked,
            changed: clicked,
            focused,
            hovered,
        }
    }

    /// Stateful press-toggle button (matches `cpui::Toggle`).
    pub fn toggle(&mut self, text: &str, active: &mut bool, style: Style) -> Response {
        let variant = if *active {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Outline
        };
        let mut resp = self.button_variant(text, variant, style);
        if resp.clicked {
            *active = !*active;
            resp.changed = true;
        } else {
            resp.changed = false;
        }
        resp
    }

    /// Pill toggle switch (`[  |##]` / `[##|  ]`, matches `cpui::Switch`).
    pub fn switch(&mut self, label: &str, on: &mut bool) -> Response {
        let (tw, th) = FONT_5X7.measure_str(label);
        let sw_w = 18;
        let sw_h = 9;
        let gap = if label.is_empty() { 0 } else { 4 };
        let rect = self.alloc_rect(sw_w + gap + tw + 4, sw_h.max(th) + 2);

        let (focused, hovered, clicked) = self.next_focus_hit(rect);
        if clicked {
            *on = !*on;
        }

        let (row_bg, row_fg) = if focused || hovered {
            (self.theme.accent, self.theme.accent_text)
        } else {
            (self.theme.bg, self.theme.text)
        };
        self.canvas.fill_rect(rect, row_bg);

        let track_y = rect.y0 + (rect.height() - sw_h) / 2;
        let track = IRect::new(rect.x0 + 2, track_y, sw_w, sw_h);
        let track_fill = if *on && !(focused || hovered) {
            self.theme.bar_fg
        } else {
            self.theme.surface
        };
        self.canvas.fill_rect(track, track_fill);
        self.canvas.stroke_rect(track, 1, row_fg);

        let knob_x = if *on { track.x1 - 7 } else { track.x0 + 2 };
        let knob_color = if *on && !(focused || hovered) {
            Color::WHITE
        } else {
            row_fg
        };
        self.canvas
            .fill_rect(IRect::new(knob_x, track.y0 + 2, 5, sw_h - 4), knob_color);

        if !label.is_empty() {
            let ty = rect.y0 + (rect.height() - th) / 2;
            FONT_5X7.draw_str(self.canvas, track.x1 + gap, ty, label, row_fg, None);
        }

        Response {
            rect,
            clicked,
            changed: clicked,
            focused,
            hovered,
        }
    }

    /// Interactive boolean checkbox (`[x] Label` / `[ ] Label`, matches `cpui::Checkbox`).
    pub fn checkbox(&mut self, label: &str, checked: &mut bool) -> Response {
        let (tw, th) = FONT_5X7.measure_str(label);
        let box_size = 9;
        let gap = if label.is_empty() { 0 } else { 4 };
        let w = box_size + gap + tw + 4;
        let h = box_size.max(th) + 2;
        let rect = self.alloc_rect(w, h);

        let (focused, hovered, clicked) = self.next_focus_hit(rect);
        if clicked {
            *checked = !*checked;
        }

        let (bg, fg) = if focused || hovered {
            (self.theme.accent, self.theme.accent_text)
        } else {
            (self.theme.bg, self.theme.text)
        };
        self.canvas.fill_rect(rect, bg);

        let box_y = rect.y0 + (rect.height() - box_size) / 2;
        let box_rect = IRect::new(rect.x0 + 2, box_y, box_size, box_size);
        self.canvas.stroke_rect(box_rect, 1, fg);
        if *checked {
            self.canvas.fill_rect(
                IRect::new(
                    box_rect.x0 + 2,
                    box_rect.y0 + 2,
                    box_size - 4,
                    box_size - 4,
                ),
                fg,
            );
        }

        if !label.is_empty() {
            let ty = rect.y0 + (rect.height() - th) / 2;
            FONT_5X7.draw_str(self.canvas, box_rect.x1 + gap, ty, label, fg, None);
        }

        Response {
            rect,
            clicked,
            changed: clicked,
            focused,
            hovered,
        }
    }

    /// Exclusive radio option (`(*) Label` / `( ) Label`, matches `cpui::Radio`).
    pub fn radio<T: Copy + PartialEq>(&mut self, label: &str, current: &mut T, value: T) -> Response {
        let (tw, th) = FONT_5X7.measure_str(label);
        let d = 9;
        let gap = if label.is_empty() { 0 } else { 4 };
        let rect = self.alloc_rect(d + gap + tw + 4, d.max(th) + 2);

        let (focused, hovered, clicked) = self.next_focus_hit(rect);
        let mut changed = false;
        if clicked && *current != value {
            *current = value;
            changed = true;
        }

        let (bg, fg) = if focused || hovered {
            (self.theme.accent, self.theme.accent_text)
        } else {
            (self.theme.bg, self.theme.text)
        };
        self.canvas.fill_rect(rect, bg);

        let cy = rect.y0 + (rect.height() - d) / 2;
        let circle = IRect::new(rect.x0 + 2, cy, d, d);
        // Chamfered octagon ring (reads clearly as a radio button even on 128x64 OLED!)
        self.paint_box(circle, None, Some(fg), 1);
        if *current == value {
            self.canvas
                .fill_rect(IRect::new(circle.x0 + 3, circle.y0 + 3, 3, 3), fg);
        }

        if !label.is_empty() {
            let ty = rect.y0 + (rect.height() - th) / 2;
            FONT_5X7.draw_str(self.canvas, circle.x1 + gap, ty, label, fg, None);
        }

        Response {
            rect,
            clicked,
            changed,
            focused,
            hovered,
        }
    }

    /// Segmented control / pill switcher (`[ A | B | C ]`, matches `cpui::Segmented`).
    pub fn segmented(&mut self, options: &[&str], selected: &mut usize, width: i32, height: i32) -> Response {
        let count = options.len().max(1) as i32;
        let outer = self.alloc_rect(width, height);
        self.canvas.fill_rect(outer, self.theme.surface);
        self.canvas.stroke_rect(outer, 1, self.theme.border);

        let seg_w = (width - 2) / count;
        let mut any_clicked = false;
        let mut changed = false;
        let mut any_focused = false;
        let mut any_hovered = false;

        for (idx, &label) in options.iter().enumerate() {
            let x0 = outer.x0 + 1 + (idx as i32) * seg_w;
            let x1 = if idx + 1 == options.len() {
                outer.x1 - 1
            } else {
                x0 + seg_w
            };
            let cell = IRect {
                x0,
                y0: outer.y0 + 1,
                x1,
                y1: outer.y1 - 1,
            };
            let (focused, hovered, clicked) = self.next_focus_hit(cell);
            any_focused |= focused;
            any_hovered |= hovered;
            if clicked {
                any_clicked = true;
                if *selected != idx {
                    *selected = idx;
                    changed = true;
                }
            }

            let is_sel = *selected == idx;
            let (bg, fg) = if focused || hovered || is_sel {
                (self.theme.accent, self.theme.accent_text)
            } else {
                (self.theme.surface, self.theme.muted_text)
            };
            self.canvas.fill_rect(cell, bg);
            if focused && !is_sel {
                self.canvas.stroke_rect(cell, 1, self.theme.border);
            }
            let (tw, th) = FONT_5X7.measure_str(label);
            let tx = cell.x0 + (cell.width() - tw) / 2;
            let ty = cell.y0 + (cell.height() - th) / 2;
            FONT_5X7.draw_str(self.canvas, tx, ty, label, fg, None);
        }

        Response {
            rect: outer,
            clicked: any_clicked,
            changed,
            focused: any_focused,
            hovered: any_hovered,
        }
    }

    /// Top navigation tab bar with active bottom indicator (matches `cpui::Tabs`).
    pub fn tabs(&mut self, titles: &[&str], selected: &mut usize, width: i32, height: i32) -> Response {
        let count = titles.len().max(1) as i32;
        let outer = self.alloc_rect(width, height);
        self.canvas
            .draw_hline(outer.x0, outer.y1 - 1, outer.width(), self.theme.border);

        let tab_w = width / count;
        let mut any_clicked = false;
        let mut changed = false;
        let mut any_focused = false;
        let mut any_hovered = false;

        for (idx, &title) in titles.iter().enumerate() {
            let x0 = outer.x0 + (idx as i32) * tab_w;
            let x1 = if idx + 1 == titles.len() {
                outer.x1
            } else {
                x0 + tab_w
            };
            let cell = IRect {
                x0,
                y0: outer.y0,
                x1,
                y1: outer.y1 - 1,
            };
            let (focused, hovered, clicked) = self.next_focus_hit(cell);
            any_focused |= focused;
            any_hovered |= hovered;
            if clicked {
                any_clicked = true;
                if *selected != idx {
                    *selected = idx;
                    changed = true;
                }
            }

            let is_sel = *selected == idx;
            let (bg, fg) = if focused || hovered {
                (self.theme.accent, self.theme.accent_text)
            } else if is_sel {
                (self.theme.surface, self.theme.text)
            } else {
                (self.theme.bg, self.theme.muted_text)
            };
            self.canvas.fill_rect(cell, bg);
            if is_sel {
                self.canvas
                    .fill_rect(IRect::new(cell.x0, outer.y1 - 2, cell.width(), 2), self.theme.accent);
            }
            let (tw, th) = FONT_5X7.measure_str(title);
            let tx = cell.x0 + (cell.width() - tw) / 2;
            let ty = cell.y0 + (cell.height() - th) / 2;
            FONT_5X7.draw_str(self.canvas, tx, ty, title, fg, None);
        }

        Response {
            rect: outer,
            clicked: any_clicked,
            changed,
            focused: any_focused,
            hovered: any_hovered,
        }
    }

    /// Interactive horizontal slider supporting pointer drag/click, `Adjust` delta, and `Confirm` step (matches `cpui::Slider`).
    pub fn slider(
        &mut self,
        width: i32,
        value: &mut i32,
        range: RangeInclusive<i32>,
    ) -> Response {
        let min = *range.start();
        let max = (*range.end()).max(min + 1);
        let span = (max - min) as i64;
        *value = (*value).clamp(min, max);

        let h = 11;
        let rect = self.alloc_rect(width, h);
        let (focused, hovered, clicked) = self.next_focus_hit(rect);

        let mut changed = false;
        let track_x0 = rect.x0 + 3;
        let track_w = (rect.width() - 6).max(1);

        if (self.input.pointer_down || self.input.pointer_clicked)
            && let Some((px, py)) = self.input.pointer
            && rect.contains(px, py)
        {
            let rel = (px - track_x0).clamp(0, track_w) as i64;
            let new_val = min + ((rel * span + (track_w as i64 / 2)) / (track_w as i64)) as i32;
            if new_val != *value {
                *value = new_val;
                changed = true;
            }
        } else if focused && self.adjust_delta != 0 {
            let new_val = (*value + self.adjust_delta).clamp(min, max);
            if new_val != *value {
                *value = new_val;
                changed = true;
            }
        } else if clicked {
            // Single-button / thumbwheel OK cycles +10% across range!
            let step = ((max - min) / 10).max(1);
            let next = if *value >= max { min } else { (*value + step).min(max) };
            *value = next;
            changed = true;
        }

        if focused || hovered {
            self.canvas.stroke_rect(rect, 1, self.theme.accent);
        }

        let track_y = rect.y0 + h / 2 - 1;
        let filled_w = ((((*value - min) as i64) * (track_w as i64)) / span) as i32;
        self.canvas.fill_rect(
            IRect::new(track_x0, track_y, track_w, 3),
            self.theme.bar_bg,
        );
        self.canvas
            .stroke_rect(IRect::new(track_x0, track_y, track_w, 3), 1, self.theme.border);
        if filled_w > 0 {
            self.canvas.fill_rect(
                IRect::new(track_x0, track_y, filled_w, 3),
                self.theme.bar_fg,
            );
        }

        let knob_x = (track_x0 + filled_w - 2).clamp(rect.x0 + 1, rect.x1 - 6);
        let knob_color = if focused || hovered {
            self.theme.accent
        } else {
            self.theme.text
        };
        self.canvas
            .fill_rect(IRect::new(knob_x, rect.y0 + 1, 5, h - 2), knob_color);

        Response {
            rect,
            clicked,
            changed,
            focused,
            hovered,
        }
    }

    /// Stepper number input (`[-] 42 [+]`, matches `cpui::NumberInput`).
    pub fn number_input(
        &mut self,
        value: &mut i32,
        range: RangeInclusive<i32>,
        step: i32,
    ) -> Response {
        let min = *range.start();
        let max = *range.end();
        let step = step.max(1);
        *value = (*value).clamp(min, max);

        let mut changed = false;
        let mut any_clicked = false;
        let mut any_focused = false;
        let outer = self.row(Style::row().gap(2).h(13).w(66), |ui| {
            let dec = ui.button("-", Style::new().w(15).h(13));
            let mut num = FixedText::<12>::new();
            num.push_i32(*value);
            ui.label_with(
                num.as_str(),
                Style::new()
                    .w(32)
                    .h(13)
                    .px(3)
                    .py(3)
                    .bg(ui.theme.surface)
                    .border(ui.theme.border),
            );
            let inc = ui.button("+", Style::new().w(15).h(13));
            if dec.clicked() && *value > min {
                *value = (*value - step).max(min);
                changed = true;
            }
            if inc.clicked() && *value < max {
                *value = (*value + step).min(max);
                changed = true;
            }
            any_clicked = dec.clicked() || inc.clicked();
            any_focused = dec.focused() || inc.focused();
        });

        Response {
            rect: outer,
            clicked: any_clicked,
            changed,
            focused: any_focused,
            hovered: false,
        }
    }

    /// Compact 8-phase animated activity indicator (matches `cpui::Spinner`).
    pub fn spinner(&mut self, phase: u32) -> IRect {
        let rect = self.alloc_rect(11, 11);
        // 8 perimeter dots around a 9x9 square
        const DOTS: [(i32, i32); 8] = [
            (4, 1),
            (7, 2),
            (8, 5),
            (7, 8),
            (4, 9),
            (1, 8),
            (0, 5),
            (1, 2),
        ];
        let head = (phase % 8) as usize;
        for (i, &(dx, dy)) in DOTS.iter().enumerate() {
            let active = i == head || (i + 1) % 8 == head || (i + 2) % 8 == head;
            let c = if active {
                self.theme.accent
            } else {
                self.theme.border
            };
            let sz = if i == head { 2 } else { 1 };
            self.canvas
                .fill_rect(IRect::new(rect.x0 + dx, rect.y0 + dy, sz, sz), c);
        }
        rect
    }

    /// Horizontal step progress indicator (`[1]--[2]--[3]`, matches `cpui::Steps`).
    pub fn steps(&mut self, labels: &[&str], current: usize, width: i32) -> IRect {
        let rect = self.alloc_rect(width, 11);
        if labels.is_empty() {
            return rect;
        }
        let n = labels.len() as i32;
        let slot_w = width / n;
        for (i, &lbl) in labels.iter().enumerate() {
            let x0 = rect.x0 + (i as i32) * slot_w;
            let done_or_cur = i <= current;
            let (bg, fg) = if done_or_cur {
                (self.theme.accent, self.theme.accent_text)
            } else {
                (self.theme.surface, self.theme.muted_text)
            };
            let pill_w = (slot_w - 3).max(8);
            let pill = IRect::new(x0, rect.y0, pill_w, 11);
            self.canvas.fill_rect(pill, bg);
            self.canvas.stroke_rect(pill, 1, self.theme.border);
            let (tw, th) = FONT_5X7.measure_str(lbl);
            let tx = pill.x0 + (pill.width() - tw).max(0) / 2;
            let ty = pill.y0 + (pill.height() - th) / 2;
            FONT_5X7.draw_str(self.canvas, tx, ty, lbl, fg, None);
        }
        rect
    }

    /// Compact data table with header and row dividers (matches `cpui::Table`).
    pub fn table<const COLS: usize>(
        &mut self,
        headers: &[&str; COLS],
        rows: &[[&str; COLS]],
        width: i32,
        row_height: i32,
    ) -> IRect {
        let total_rows = 1 + rows.len() as i32;
        let h = total_rows * row_height + 1;
        let rect = self.alloc_rect(width, h);
        self.canvas.fill_rect(rect, self.theme.surface);
        self.canvas.stroke_rect(rect, 1, self.theme.border);

        let col_w = (width - 2) / (COLS.max(1) as i32);
        // Header row
        let hdr_rect = IRect::new(rect.x0 + 1, rect.y0 + 1, width - 2, row_height - 1);
        self.canvas.fill_rect(hdr_rect, self.theme.bg);
        for (c, &h_txt) in headers.iter().enumerate() {
            let cx = rect.x0 + 3 + (c as i32) * col_w;
            let cy = hdr_rect.y0 + (hdr_rect.height() - FONT_5X7.glyph_height()).max(0) / 2;
            FONT_5X7.draw_str(self.canvas, cx, cy, h_txt, self.theme.muted_text, None);
        }
        self.canvas
            .draw_hline(rect.x0 + 1, rect.y0 + row_height, width - 2, self.theme.border);

        let clip = self.canvas.clip_rect();
        for (r_idx, row) in rows.iter().enumerate() {
            let ry = rect.y0 + 1 + ((r_idx as i32) + 1) * row_height;
            let r_rect = IRect::new(rect.x0 + 1, ry, width - 2, row_height - 1);
            if !r_rect.intersect(clip).is_empty() {
                for (c, &cell) in row.iter().enumerate() {
                    let cx = rect.x0 + 3 + (c as i32) * col_w;
                    let cy = r_rect.y0 + (r_rect.height() - FONT_5X7.glyph_height()).max(0) / 2;
                    FONT_5X7.draw_str(self.canvas, cx, cy, cell, self.theme.text, None);
                }
            }
        }
        rect
    }

    /// Custom immediate-mode drawing area (waveforms, gauges, charts; matches `cpui::Ui::canvas`).
    pub fn canvas_area(
        &mut self,
        width: i32,
        height: i32,
        paint: impl FnOnce(&mut C, IRect, Theme),
    ) -> IRect {
        let rect = self.alloc_rect(width, height);
        if !rect.intersect(self.canvas.clip_rect()).is_empty() {
            paint(self.canvas, rect, self.theme);
        }
        rect
    }

    /// Compact virtualized scrollable list (only draws rows visible in the viewport).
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
            let row_rect = IRect::new(
                rect.x0 + 1,
                rect.y0 + 1 + (row as i32) * item_height,
                w - 2,
                item_height - 1,
            );
            if self.input.pointer_clicked
                && self
                    .input
                    .pointer
                    .is_some_and(|(px, py)| row_rect.contains(px, py))
            {
                clicked_item = Some(idx);
            }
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
            let max_text_w = (row_rect.width() - 6).max(0);
            let max_chars = ((max_text_w + 1) / FONT_5X7.advance_x()).max(0) as usize;
            let raw_item = items[idx];
            let clipped_item = match raw_item.char_indices().nth(max_chars) {
                Some((byte_idx, _)) => &raw_item[..byte_idx],
                None => raw_item,
            };
            FONT_5X7.draw_str(self.canvas, row_rect.x0 + 3, ty, clipped_item, fg, None);
        }

        (
            Response {
                rect,
                clicked: clicked_item.is_some(),
                changed: clicked_item.is_some(),
                focused: false,
                hovered: false,
            },
            clicked_item,
        )
    }
}
