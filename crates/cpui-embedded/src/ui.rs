//! `#![no_std]` CPUI immediate-mode layout, animation integration, and embedded component suite.
//!
//! Brings the ergonomic API, motion system, vector icons, and widget catalog of
//! [CPUI](https://cpui.io/zh-cn/components/) to `#![no_std]` zero-heap targets:
//! - **Layout & Containers**: `App`, `Ui`, `Style::column()/row()`, `container`, `col`, `row`,
//!   `card`, `divider`, `spacer`
//! - **Typography & Status**: `heading`, `label`, `muted`, `badge` (`Tone`), `kbd`, `alert`,
//!   `avatar` (`StatusState`), `skeleton`
//! - **Icons**: `icon`, `icon_rotated`, `icon_button` (298 vector icons via `cpui-icons`)
//! - **Actions & Inputs**: `button`, `button_variant` (`ButtonVariant`), `toggle`, `switch`
//!   (animated sliding knob), `checkbox` (animated check fill), `radio` (animated dot), `slider`
//!   (animated thumb), `number_input`, `select` (animated option transition)
//! - **Navigation & Disclosure**: `tabs` (gliding underline), `segmented` (gliding pill with
//!   dynamic contrast), `pagination` (gliding page pill), `steps`, `collapsible` (rotating
//!   chevron + clipped smooth height reveal), `accordion_item`, `tree_item`
//! - **Data, Charts & Overlays**: `progress` / `bar` / `bar_framed` (smooth easing), `spinner`,
//!   `gauge` (240° animated arc dial + needle), `table`, `list` (smooth pixel-gliding scroll +
//!   scrollbar), `canvas_area`, `toast` (spring slide-in overlay), `dialog` (modal popup)

use core::f32::consts::PI;
use core::ops::RangeInclusive;

use cpui_icons::{IconName, Shape};

use crate::IRect;
use crate::font::{
    FONT_5X7, TextFont, draw_text_line, draw_text_wrapped, measure_text_wrapped,
};
use crate::icon::draw_shapes_rotated;
use crate::motion::{AnimContext, AnimKey, Motion};
use crate::pixel::Color;
use crate::surface::{Canvas, ClippedCanvas};
use crate::text::FixedText;

/// Application trait mirroring upstream `cpui::App`, generic over any [`Canvas`] surface.
pub trait App {
    /// Declares and renders the immediate-mode interface for the current strip, page, or frame.
    fn ui<C: Canvas + ?Sized>(&mut self, ui: &mut Ui<'_, C>);
}

/// Semantic status tone for [`Ui::badge`], [`Ui::alert`], and [`Ui::toast`] (matches `cpui::Tone`).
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

/// Visual prominence variant for [`Ui::button_variant`] and [`Ui::icon_button`] (matches `cpui::ButtonVariant`).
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

/// Presence / node state dot for [`Ui::avatar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum StatusState {
    #[default]
    Online,
    Busy,
    Warning,
    Offline,
}

/// Result returned by [`Ui::dialog`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum DialogAction {
    #[default]
    None,
    Confirmed,
    Cancelled,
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

    /// Whether this theme targets a 1-bit monochrome display.
    #[inline]
    pub const fn is_mono(&self) -> bool {
        self.bg.r == self.bg.g
            && self.bg.g == self.bg.b
            && (self.bg.r == 0 || self.bg.r == 255)
            && self.accent.r == self.text.r
    }

    /// Resolves `(bg, fg, border)` colors for a semantic [`Tone`].
    pub const fn tone_colors(&self, tone: Tone) -> (Color, Color, Color) {
        if self.is_mono() {
            return match tone {
                Tone::Neutral | Tone::Info => (self.surface, self.text, self.border),
                Tone::Success | Tone::Warning | Tone::Danger => {
                    (self.accent, self.accent_text, self.border)
                }
            };
        }
        match tone {
            Tone::Neutral => (self.surface, self.text, self.border),
            Tone::Info => (
                Color::from_hex(0x1E3A5F),
                Color::from_hex(0x93C5FD),
                self.accent,
            ),
            Tone::Success => (
                Color::from_hex(0x143824),
                Color::from_hex(0x86EFAC),
                self.bar_fg,
            ),
            Tone::Warning => (
                Color::from_hex(0x3B2A11),
                Color::from_hex(0xFDE68A),
                self.warning,
            ),
            Tone::Danger => (
                Color::from_hex(0x3F181C),
                Color::from_hex(0xFCA5A5),
                self.danger,
            ),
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
    anim: Option<&'a mut (dyn AnimContext + 'static)>,
    font: &'static dyn TextFont,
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
    anim_seq: usize,
}

impl<'a, C: Canvas + ?Sized> Ui<'a, C> {
    /// Creates a root UI context covering `screen` (vertical column layout by default).
    pub fn new(canvas: &'a mut C, screen: IRect, theme: Theme, input: Input) -> Self {
        Self {
            canvas,
            anim: None,
            font: &FONT_5X7,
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
            anim_seq: 0,
        }
    }

    /// Selects the active [`TextFont`] (e.g. [`crate::FONT_CJK_12_1BPP`], [`crate::FONT_CJK_15_4BPP`], [`crate::FONT_CJK_20_4BPP`]).
    #[inline]
    pub fn with_font(mut self, font: &'static dyn TextFont) -> Self {
        self.font = font;
        self
    }

    /// Dynamically switches the active [`TextFont`] for subsequent widgets in this container.
    #[inline]
    pub fn set_font(&mut self, font: &'static dyn TextFont) {
        self.font = font;
    }

    /// Active [`TextFont`] reference.
    #[inline]
    pub fn font(&self) -> &'static dyn TextFont {
        self.font
    }

    /// Temporarily overrides [`Self::font`] inside `f`, restoring the previous font afterwards.
    pub fn with_scoped_font(&mut self, font: &'static dyn TextFont, f: impl FnOnce(&mut Self)) {
        let prev = self.font;
        self.font = font;
        f(self);
        self.font = prev;
    }

    /// Attaches a zero-heap [`crate::Animator`] enabling automatic widget & custom animations.
    #[inline]
    pub fn with_animator(mut self, anim: &'a mut (dyn AnimContext + 'static)) -> Self {
        self.anim = Some(anim);
        self
    }

    /// Sets the currently focused interactive widget index (for keypad/encoder navigation).
    #[inline]
    pub fn with_focus(mut self, focus_index: usize) -> Self {
        self.focus_index = focus_index;
        self
    }

    /// Attaches an encoder/arrow value adjustment delta for focused sliders, selects & steppers.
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

    fn next_widget_key(&mut self, tag: &[u8]) -> AnimKey {
        let seq = self.anim_seq;
        self.anim_seq = self.anim_seq.wrapping_add(1);
        AnimKey::from_bytes(tag).with_index(seq)
    }

    /// Eases a scalar value toward `target` using [`Motion::DEFAULT`] (`120 ms` `EaseOut`, matches `cpui::Ui::animate`).
    ///
    /// Automatically marks the current container bounds dirty while the transition is in flight.
    pub fn animate(&mut self, key: impl Into<AnimKey>, target: f32) -> f32 {
        self.animate_with(key, target, Motion::DEFAULT)
    }

    /// Eases a scalar value toward `target` with custom [`Motion`] (`seconds` + [`crate::Easing`], matches `cpui::Ui::animate_with`).
    pub fn animate_with(&mut self, key: impl Into<AnimKey>, target: f32, motion: Motion) -> f32 {
        let dirty = self.bounds;
        match self.anim.as_deref_mut() {
            Some(a) => a.step_range(key.into(), 0, target, motion, Some(dirty)),
            None => target,
        }
    }

    /// Eases a boolean state between `0.0` (`false`) and `1.0` (`true`) with `motion`.
    pub fn animate_bool(&mut self, key: impl Into<AnimKey>, on: bool, motion: Motion) -> f32 {
        self.animate_with(key, if on { 1.0 } else { 0.0 }, motion)
    }

    /// Eases a pixel coordinate or length toward `target` where the whole move takes `motion.seconds`.
    pub fn animate_length(&mut self, key: impl Into<AnimKey>, target: f32, motion: Motion) -> f32 {
        let dirty = self.bounds;
        match self.anim.as_deref_mut() {
            Some(a) => a.step_length(key.into(), 0, target, motion, Some(dirty)),
            None => target,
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
            anim: self.anim.as_deref_mut(),
            font: self.font,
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
            anim_seq: self.anim_seq,
        };
        f(&mut child);
        self.focus_cursor = child.focus_cursor;
        self.anim_seq = child.anim_seq;
        outer
    }

    /// Places a sub-UI directly at absolute physical coordinates `rect` (used by Visual UI Designer
    /// layouts and free-form HUD overlays while sharing focus, input, font, and [`crate::Animator`]).
    pub fn at(&mut self, rect: IRect, f: impl FnOnce(&mut Ui<'_, C>)) -> IRect {
        let mut child = Ui {
            canvas: self.canvas,
            anim: self.anim.as_deref_mut(),
            font: self.font,
            bounds: rect,
            cursor_x: rect.x0,
            cursor_y: rect.y0,
            direction: Axis::Col,
            gap: 2,
            has_child: false,
            theme: self.theme,
            input: self.input,
            focus_index: self.focus_index,
            focus_cursor: self.focus_cursor,
            adjust_delta: self.adjust_delta,
            anim_seq: self.anim_seq,
        };
        f(&mut child);
        self.focus_cursor = child.focus_cursor;
        self.anim_seq = child.anim_seq;
        rect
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

    /// Vector icon from [`cpui_icons::IconName`] rendered at `size × size` physical pixels (matches `cpui::Ui::icon`).
    #[inline]
    pub fn icon(&mut self, name: IconName, size: i32, color: Color) -> Response {
        let rect = self.alloc_rect(size, size);
        draw_shapes_rotated(self.canvas, &name.shapes(), rect.x0, rect.y0, size, 0.0, color);
        Response {
            rect,
            ..Response::default()
        }
    }

    /// Rotated vector icon (`angle_deg` clockwise) — great for spinning `Loader`/`Refresh` or disclosure chevrons.
    #[inline]
    pub fn icon_rotated(
        &mut self,
        name: IconName,
        size: i32,
        angle_deg: f32,
        color: Color,
    ) -> Response {
        let rect = self.alloc_rect(size, size);
        draw_shapes_rotated(
            self.canvas,
            &name.shapes(),
            rect.x0,
            rect.y0,
            size,
            angle_deg,
            color,
        );
        Response {
            rect,
            ..Response::default()
        }
    }

    /// Emphasized section heading with subtle accent underline bar (matches `cpui::Ui::heading`).
    pub fn heading(&mut self, text: &str) -> Response {
        let (tw, th) = self.font.measure_line(text);
        let rect = self.alloc_rect(tw, th + 3);
        draw_text_line(self.font, self.canvas, rect.x0, rect.y0, text, self.theme.text, None);
        self.canvas
            .draw_hline(rect.x0, rect.y0 + th + 1, tw.min(32), self.theme.accent);
        Response {
            rect,
            ..Response::default()
        }
    }

    /// Renders a text label using the active [`TextFont`].
    pub fn label(&mut self, text: &str) -> Response {
        self.label_with(text, Style::new())
    }

    /// Secondary muted text label.
    pub fn muted(&mut self, text: &str) -> Response {
        self.label_with(text, Style::new().fg(self.theme.muted_text))
    }

    /// Renders a single-line text label with an explicit [`TextFont`] (e.g. `12px`/`15px`/`20px` CJK AA font).
    pub fn text_sized(
        &mut self,
        text: &str,
        font: &'static dyn TextFont,
        color: Color,
    ) -> Response {
        let (tw, th) = font.measure_line(text);
        let rect = self.alloc_rect(tw, th);
        draw_text_line(font, self.canvas, rect.x0, rect.y0, text, color, None);
        Response {
            rect,
            ..Response::default()
        }
    }

    /// Multi-line auto-wrapped paragraph supporting mixed Chinese CJK + English word wrapping!
    pub fn paragraph(&mut self, text: &str, max_width: Option<i32>) -> IRect {
        let avail_w = max_width.unwrap_or_else(|| self.available_rect().width()).max(12);
        let (_, total_h) = measure_text_wrapped(self.font, text, avail_w);
        let rect = self.alloc_rect(avail_w, total_h);
        if !rect.intersect(self.canvas.clip_rect()).is_empty() {
            draw_text_wrapped(
                self.font,
                self.canvas,
                rect.x0,
                rect.y0,
                avail_w,
                text,
                self.theme.text,
            );
        }
        rect
    }

    /// Renders a styled text label.
    pub fn label_with(&mut self, text: &str, style: Style) -> Response {
        let (tw, th) = self.font.measure_line(text);
        let w = style.width.unwrap_or(tw + style.pad_x * 2);
        let h = style.height.unwrap_or(th + style.pad_y * 2);
        let rect = self.alloc_rect(w, h);
        self.paint_box(rect, style.bg, style.border, style.rounded);
        let fg = style.fg.unwrap_or(self.theme.text);
        draw_text_line(
            self.font,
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
        let (tw, th) = self.font.measure_line(text);
        let (bg, fg, border) = self.theme.tone_colors(tone);
        let rect = self.alloc_rect(tw + 8, th + 4);
        self.paint_box(rect, Some(bg), Some(border), 1);
        draw_text_line(self.font, self.canvas, rect.x0 + 4, rect.y0 + 2, text, fg, None);
        Response {
            rect,
            ..Response::default()
        }
    }

    /// Compact user / node avatar chip with live [`StatusState`] corner dot (matches `cpui::Avatar`).
    pub fn avatar(&mut self, initials: &str, status: StatusState) -> Response {
        let fh = self.font.line_height();
        let h = (fh + 6).max(13);
        let w = (h + 3).max(16);
        let rect = self.alloc_rect(w, h);
        self.paint_box(rect, Some(self.theme.surface), Some(self.theme.border), 1);
        let mut short = FixedText::<8>::new();
        for ch in initials.chars().take(2) {
            let _ = short.push_str(ch.encode_utf8(&mut [0; 4]));
        }
        let (tw, th) = self.font.measure_line(short.as_str());
        let tx = rect.x0 + (rect.width() - tw).max(0) / 2;
        let ty = rect.y0 + (rect.height() - th).max(0) / 2;
        draw_text_line(
            self.font,
            self.canvas,
            tx,
            ty,
            short.as_str(),
            self.theme.text,
            None,
        );

        let dot_color = if self.theme.is_mono() {
            match status {
                StatusState::Offline => self.theme.bg,
                _ => self.theme.accent,
            }
        } else {
            match status {
                StatusState::Online => self.theme.bar_fg,
                StatusState::Busy => self.theme.danger,
                StatusState::Warning => self.theme.warning,
                StatusState::Offline => self.theme.muted_text,
            }
        };
        let dot = IRect::new(rect.x1 - 4, rect.y1 - 4, 3, 3);
        self.canvas.fill_rect(dot, dot_color);
        if status == StatusState::Offline {
            self.canvas.stroke_rect(dot, 1, self.theme.border);
        }
        Response {
            rect,
            ..Response::default()
        }
    }

    /// Animated sweeping shimmer placeholder bar for loading states (matches `cpui::Ui::skeleton`).
    pub fn skeleton(&mut self, width: i32, height: i32, phase: u32) -> IRect {
        let rect = self.alloc_rect(width, height);
        self.paint_box(rect, Some(self.theme.surface), Some(self.theme.border), 1);
        let inner_w = (width - 4).max(1);
        let band_w = (inner_w / 3).max(4);
        let travel = (inner_w + band_w) as u32;
        let pos = ((phase * 3) % travel.max(1)) as i32 - band_w;
        let x0 = (rect.x0 + 2 + pos).clamp(rect.x0 + 1, rect.x1 - 1);
        let x1 = (rect.x0 + 2 + pos + band_w).clamp(rect.x0 + 1, rect.x1 - 1);
        if x1 > x0 && rect.height() > 2 {
            let shimmer_c = if self.theme.is_mono() {
                self.theme.accent
            } else {
                self.theme.surface.lerp(self.theme.border, 0.75)
            };
            self.canvas.fill_rect(
                IRect {
                    x0,
                    y0: rect.y0 + 1,
                    x1,
                    y1: rect.y1 - 1,
                },
                shimmer_c,
            );
        }
        rect
    }

    /// Keycap shortcut indicator (`[UP]`, `[OK]`, `[TAB]`, matches `cpui::Kbd`).
    pub fn kbd(&mut self, key: &str) -> Response {
        let (tw, th) = self.font.measure_line(key);
        let rect = self.alloc_rect(tw + 6, th + 4);
        self.canvas.fill_rect(rect, self.theme.surface);
        self.canvas.stroke_rect(rect, 1, self.theme.border);
        draw_text_line(
            self.font,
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

    /// Callout alert banner with left accent stripe and automatic multi-line CJK/word wrapping (matches `cpui::Alert`).
    pub fn alert(&mut self, tone: Tone, title: &str, message: &str) -> IRect {
        let (bg, fg, border) = self.theme.tone_colors(tone);
        let avail_w = self.available_rect().width();
        let fh = self.font.line_height();
        let has_msg = !message.is_empty();
        let inner_txt_w = (avail_w - 10).max(12);
        let msg_h = if has_msg {
            measure_text_wrapped(self.font, message, inner_txt_w).1
        } else {
            0
        };
        let h = if has_msg {
            (fh + msg_h + 9).max(24)
        } else {
            (fh + 6).max(13)
        };
        let rect = self.alloc_rect(avail_w, h);
        self.canvas.fill_rect(rect, bg);
        self.canvas.stroke_rect(rect, 1, border);
        self.canvas
            .fill_rect(IRect::new(rect.x0, rect.y0, 3, rect.height()), border);
        draw_text_line(self.font, self.canvas, rect.x0 + 6, rect.y0 + 3, title, fg, None);
        if has_msg {
            draw_text_wrapped(
                self.font,
                self.canvas,
                rect.x0 + 6,
                rect.y0 + fh + 6,
                inner_txt_w,
                message,
                self.theme.text,
            );
        }
        rect
    }

    /// Renders an opaque horizontal progress bar compatible with [`IRect::bar_damage`].
    pub fn bar(&mut self, width: i32, height: i32, filled_px: u32) -> Response {
        let key = self.next_widget_key(b"bar");
        let rect = self.alloc_rect(width, height);
        let shown_px = match self.anim.as_deref_mut() {
            Some(a) => {
                (a.step_length(key, 0, filled_px as f32, Motion::REVEAL, Some(rect)) + 0.5) as u32
            }
            None => filled_px,
        };
        self.canvas
            .draw_bar(rect, shown_px, self.theme.bar_fg, self.theme.bar_bg);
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
        let key = self.next_widget_key(b"bar_framed");
        let outer = self.alloc_rect(width, height);
        self.canvas.stroke_rect(outer, 1, border);
        let inner = IRect {
            x0: outer.x0 + 1,
            y0: outer.y0 + 1,
            x1: (outer.x1 - 1).max(outer.x0 + 1),
            y1: (outer.y1 - 1).max(outer.y0 + 1),
        };
        let shown_px = match self.anim.as_deref_mut() {
            Some(a) => {
                (a.step_length(key, 0, filled_px as f32, Motion::REVEAL, Some(inner)) + 0.5) as u32
            }
            None => filled_px,
        };
        self.canvas
            .draw_bar(inner, shown_px, self.theme.bar_fg, self.theme.bar_bg);
        Response {
            rect: inner,
            ..Response::default()
        }
    }

    /// Percentage progress component (`0..=100`, smoothly eases when [`crate::Animator`] is attached).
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
        let key = self.next_widget_key(b"btn");
        let (tw, th) = self.font.measure_line(text);
        let pad_x = if style.pad_x == 0 { 4 } else { style.pad_x };
        let pad_y = if style.pad_y == 0 { 2 } else { style.pad_y };
        let w = style.width.unwrap_or(tw + pad_x * 2);
        let h = style.height.unwrap_or(th + pad_y * 2);
        let rect = self.alloc_rect(w, h);

        let (focused, hovered, clicked) = self.next_focus_hit(rect);
        let hot = focused || hovered;
        let hot_t = match self.anim.as_deref_mut() {
            Some(a) => a.step_range(
                key,
                0,
                if hot { 1.0 } else { 0.0 },
                Motion::DEFAULT,
                Some(rect),
            ),
            None => {
                if hot {
                    1.0
                } else {
                    0.0
                }
            }
        };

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

        let (bg, fg, border) = if self.theme.is_mono() {
            if hot {
                (
                    Some(self.theme.accent),
                    self.theme.accent_text,
                    Some(self.theme.border),
                )
            } else {
                (base_bg, base_fg, base_bd)
            }
        } else if hot_t > 0.01 {
            let from_bg = base_bg.unwrap_or(self.theme.bg);
            (
                Some(from_bg.lerp(self.theme.accent, hot_t)),
                base_fg.lerp(self.theme.accent_text, hot_t),
                Some(
                    base_bd
                        .unwrap_or(self.theme.border)
                        .lerp(self.theme.border, hot_t),
                ),
            )
        } else {
            (base_bg, base_fg, base_bd)
        };

        self.paint_box(rect, bg, border, style.rounded);

        let text_x = rect.x0 + (rect.width() - tw) / 2;
        let text_y = rect.y0 + (rect.height() - th) / 2;
        draw_text_line(self.font, self.canvas, text_x, text_y, text, fg, None);

        Response {
            rect,
            clicked,
            changed: clicked,
            focused,
            hovered,
        }
    }

    /// Button with leading [`IconName`] vector icon and optional text label (matches `cpui::Button::icon`).
    #[inline]
    pub fn icon_button(
        &mut self,
        icon: IconName,
        text: &str,
        variant: ButtonVariant,
        style: Style,
    ) -> Response {
        self.icon_shapes_button(&icon.shapes(), text, variant, style)
    }

    fn icon_shapes_button(
        &mut self,
        icon_shapes: &[Shape],
        text: &str,
        variant: ButtonVariant,
        style: Style,
    ) -> Response {
        let key = self.next_widget_key(b"ibtn");
        let (tw, th) = self.font.measure_line(text);
        let icon_sz = if style.height.unwrap_or(13) >= 18 {
            12
        } else {
            9
        };
        let inner_gap = if text.is_empty() { 0 } else { 3 };
        let pad_x = if style.pad_x == 0 { 3 } else { style.pad_x };
        let pad_y = if style.pad_y == 0 { 2 } else { style.pad_y };
        let content_w = icon_sz + inner_gap + tw;
        let w = style.width.unwrap_or(content_w + pad_x * 2);
        let h = style.height.unwrap_or(icon_sz.max(th) + pad_y * 2);
        let rect = self.alloc_rect(w, h);

        let (focused, hovered, clicked) = self.next_focus_hit(rect);
        let hot = focused || hovered;
        let hot_t = match self.anim.as_deref_mut() {
            Some(a) => a.step_range(
                key,
                0,
                if hot { 1.0 } else { 0.0 },
                Motion::DEFAULT,
                Some(rect),
            ),
            None => {
                if hot {
                    1.0
                } else {
                    0.0
                }
            }
        };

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

        let (bg, fg, border) = if self.theme.is_mono() {
            if hot {
                (
                    Some(self.theme.accent),
                    self.theme.accent_text,
                    Some(self.theme.border),
                )
            } else {
                (base_bg, base_fg, base_bd)
            }
        } else if hot_t > 0.01 {
            (
                Some(base_bg.unwrap_or(self.theme.bg).lerp(self.theme.accent, hot_t)),
                base_fg.lerp(self.theme.accent_text, hot_t),
                Some(
                    base_bd
                        .unwrap_or(self.theme.border)
                        .lerp(self.theme.border, hot_t),
                ),
            )
        } else {
            (base_bg, base_fg, base_bd)
        };

        self.paint_box(rect, bg, border, style.rounded);
        let start_x = rect.x0 + (rect.width() - content_w).max(0) / 2;
        let icon_y = rect.y0 + (rect.height() - icon_sz) / 2;
        draw_shapes_rotated(self.canvas, icon_shapes, start_x, icon_y, icon_sz, 0.0, fg);
        if !text.is_empty() {
            let text_y = rect.y0 + (rect.height() - th) / 2;
            draw_text_line(
                self.font,
                self.canvas,
                start_x + icon_sz + inner_gap,
                text_y,
                text,
                fg,
                None,
            );
        }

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

    /// Pill toggle switch (`[  |##]` -> `[##|  ]`) with smooth sliding knob & color transition (matches `cpui::Switch`).
    pub fn switch(&mut self, label: &str, on: &mut bool) -> Response {
        let key = self.next_widget_key(b"switch");
        let (tw, th) = self.font.measure_line(label);
        let sw_w = 18;
        let sw_h = 9;
        let gap = if label.is_empty() { 0 } else { 4 };
        let rect = self.alloc_rect(sw_w + gap + tw + 4, sw_h.max(th) + 2);

        let (focused, hovered, clicked) = self.next_focus_hit(rect);
        if clicked {
            *on = !*on;
        }

        let t = match self.anim.as_deref_mut() {
            Some(a) => a.step_range(
                key,
                0,
                if *on { 1.0 } else { 0.0 },
                Motion::DEFAULT,
                Some(rect),
            ),
            None => {
                if *on {
                    1.0
                } else {
                    0.0
                }
            }
        };

        let (row_bg, row_fg) = if focused || hovered {
            (self.theme.accent, self.theme.accent_text)
        } else {
            (self.theme.bg, self.theme.text)
        };
        self.canvas.fill_rect(rect, row_bg);

        let track_y = rect.y0 + (rect.height() - sw_h) / 2;
        let track = IRect::new(rect.x0 + 2, track_y, sw_w, sw_h);
        let track_fill = if focused || hovered || self.theme.is_mono() {
            self.theme.surface
        } else {
            self.theme.surface.lerp(self.theme.bar_fg, t)
        };
        self.canvas.fill_rect(track, track_fill);
        self.canvas.stroke_rect(track, 1, row_fg);

        let travel = (sw_w - 9) as f32; // track.x0 + 2 .. track.x1 - 7
        let knob_x = track.x0 + 2 + (travel * t + 0.5) as i32;
        let knob_color = if !self.theme.is_mono() && t > 0.5 && !(focused || hovered) {
            Color::WHITE
        } else {
            row_fg
        };
        self.canvas
            .fill_rect(IRect::new(knob_x, track.y0 + 2, 5, sw_h - 4), knob_color);

        if !label.is_empty() {
            let ty = rect.y0 + (rect.height() - th) / 2;
            draw_text_line(self.font, self.canvas, track.x1 + gap, ty, label, row_fg, None);
        }

        Response {
            rect,
            clicked,
            changed: clicked,
            focused,
            hovered,
        }
    }

    /// Interactive boolean checkbox (`[x] Label` / `[ ] Label`) with animated center check growth (matches `cpui::Checkbox`).
    pub fn checkbox(&mut self, label: &str, checked: &mut bool) -> Response {
        let key = self.next_widget_key(b"chk");
        let (tw, th) = self.font.measure_line(label);
        let box_size = 9;
        let gap = if label.is_empty() { 0 } else { 4 };
        let w = box_size + gap + tw + 4;
        let h = box_size.max(th) + 2;
        let rect = self.alloc_rect(w, h);

        let (focused, hovered, clicked) = self.next_focus_hit(rect);
        if clicked {
            *checked = !*checked;
        }

        let t = match self.anim.as_deref_mut() {
            Some(a) => a.step_range(
                key,
                0,
                if *checked { 1.0 } else { 0.0 },
                Motion::DEFAULT,
                Some(rect),
            ),
            None => {
                if *checked {
                    1.0
                } else {
                    0.0
                }
            }
        };

        let (bg, fg) = if focused || hovered {
            (self.theme.accent, self.theme.accent_text)
        } else {
            (self.theme.bg, self.theme.text)
        };
        self.canvas.fill_rect(rect, bg);

        let box_y = rect.y0 + (rect.height() - box_size) / 2;
        let box_rect = IRect::new(rect.x0 + 2, box_y, box_size, box_size);
        self.canvas.stroke_rect(box_rect, 1, fg);
        let fill_sz = (((box_size - 4) as f32) * t + 0.5) as i32;
        if fill_sz > 0 {
            let offset = (box_size - fill_sz) / 2;
            self.canvas.fill_rect(
                IRect::new(box_rect.x0 + offset, box_rect.y0 + offset, fill_sz, fill_sz),
                fg,
            );
        }

        if !label.is_empty() {
            let ty = rect.y0 + (rect.height() - th) / 2;
            draw_text_line(self.font, self.canvas, box_rect.x1 + gap, ty, label, fg, None);
        }

        Response {
            rect,
            clicked,
            changed: clicked,
            focused,
            hovered,
        }
    }

    /// Exclusive radio option (`(*) Label` / `( ) Label`) with animated center dot (matches `cpui::Radio`).
    pub fn radio<T: Copy + PartialEq>(
        &mut self,
        label: &str,
        current: &mut T,
        value: T,
    ) -> Response {
        let key = self.next_widget_key(b"radio");
        let (tw, th) = self.font.measure_line(label);
        let d = 9;
        let gap = if label.is_empty() { 0 } else { 4 };
        let rect = self.alloc_rect(d + gap + tw + 4, d.max(th) + 2);

        let (focused, hovered, clicked) = self.next_focus_hit(rect);
        let mut changed = false;
        if clicked && *current != value {
            *current = value;
            changed = true;
        }

        let t = match self.anim.as_deref_mut() {
            Some(a) => a.step_range(
                key,
                0,
                if *current == value { 1.0 } else { 0.0 },
                Motion::DEFAULT,
                Some(rect),
            ),
            None => {
                if *current == value {
                    1.0
                } else {
                    0.0
                }
            }
        };

        let (bg, fg) = if focused || hovered {
            (self.theme.accent, self.theme.accent_text)
        } else {
            (self.theme.bg, self.theme.text)
        };
        self.canvas.fill_rect(rect, bg);

        let cy = rect.y0 + (rect.height() - d) / 2;
        let circle = IRect::new(rect.x0 + 2, cy, d, d);
        self.paint_box(circle, None, Some(fg), 1);
        let dot_sz = (3.0 * t + 0.5) as i32;
        if dot_sz > 0 {
            let off = (d - dot_sz) / 2;
            self.canvas
                .fill_rect(IRect::new(circle.x0 + off, circle.y0 + off, dot_sz, dot_sz), fg);
        }

        if !label.is_empty() {
            let ty = rect.y0 + (rect.height() - th) / 2;
            draw_text_line(self.font, self.canvas, circle.x1 + gap, ty, label, fg, None);
        }

        Response {
            rect,
            clicked,
            changed,
            focused,
            hovered,
        }
    }

    /// Segmented control (`[ A | B | C ]`) with smooth gliding selection pill and per-glyph dynamic contrast (matches `cpui::Segmented`).
    pub fn segmented(
        &mut self,
        options: &[&str],
        selected: &mut usize,
        width: i32,
        height: i32,
    ) -> Response {
        let key = self.next_widget_key(b"seg");
        let count = options.len().max(1) as i32;
        let outer = self.alloc_rect(width, height);
        self.canvas.fill_rect(outer, self.theme.surface);
        self.canvas.stroke_rect(outer, 1, self.theme.border);

        let seg_w = (width - 2) / count;
        let mut any_clicked = false;
        let mut changed = false;
        let mut any_focused = false;
        let mut any_hovered = false;
        let mut focused_idx = None;
        let mut hovered_idx = None;

        for idx in 0..options.len() {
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
            if focused {
                focused_idx = Some(idx);
            }
            if hovered {
                hovered_idx = Some(idx);
            }
            if clicked {
                any_clicked = true;
                if *selected != idx {
                    *selected = idx;
                    changed = true;
                }
            }
        }

        let sel = (*selected).min(options.len().saturating_sub(1));
        let sel_x0 = outer.x0 + 1 + (sel as i32) * seg_w;
        let sel_x1 = if sel + 1 == options.len() {
            outer.x1 - 1
        } else {
            sel_x0 + seg_w
        };
        let target_x = sel_x0 as f32;
        let target_w = (sel_x1 - sel_x0) as f32;

        let (pill_x, pill_w) = match self.anim.as_deref_mut() {
            Some(a) => {
                let px = a.step_length(key, 0, target_x, Motion::REVEAL, Some(outer));
                let pw = a.step_length(key, 1, target_w, Motion::REVEAL, Some(outer));
                ((px + 0.5) as i32, (pw + 0.5) as i32)
            }
            None => (sel_x0, sel_x1 - sel_x0),
        };

        let pill = IRect::new(pill_x, outer.y0 + 1, pill_w, outer.height() - 2);
        if !outer.intersect(self.canvas.clip_rect()).is_empty() {
            self.canvas.fill_rect(pill, self.theme.accent);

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
                let is_focus_or_hover = focused_idx == Some(idx) || hovered_idx == Some(idx);
                if is_focus_or_hover && sel != idx {
                    self.canvas.stroke_rect(cell, 1, self.theme.accent);
                }
                let (tw, th) = self.font.measure_line(label);
                let mut cx = cell.x0 + (cell.width() - tw) / 2;
                let ty = cell.y0 + (cell.height() - th) / 2;
                for ch in label.chars() {
                    let adv = self.font.char_advance(ch);
                    let mid_x = cx + adv / 2;
                    let over_pill = mid_x >= pill.x0 && mid_x < pill.x1;
                    let fg = if over_pill {
                        self.theme.accent_text
                    } else if is_focus_or_hover {
                        self.theme.text
                    } else {
                        self.theme.muted_text
                    };
                    let mut buf = [0u8; 4];
                    draw_text_line(
                        self.font,
                        self.canvas,
                        cx,
                        ty,
                        ch.encode_utf8(&mut buf),
                        fg,
                        None,
                    );
                    cx += adv;
                }
            }
        }

        Response {
            rect: outer,
            clicked: any_clicked,
            changed,
            focused: any_focused,
            hovered: any_hovered,
        }
    }

    /// Top navigation tab bar with smoothly gliding active bottom indicator (matches `cpui::Tabs`).
    pub fn tabs(
        &mut self,
        titles: &[&str],
        selected: &mut usize,
        width: i32,
        height: i32,
    ) -> Response {
        let key = self.next_widget_key(b"tabs");
        let count = titles.len().max(1) as i32;
        let outer = self.alloc_rect(width, height);
        self.canvas
            .draw_hline(outer.x0, outer.y1 - 1, outer.width(), self.theme.border);

        let tab_w = width / count;
        let mut any_clicked = false;
        let mut changed = false;
        let mut any_focused = false;
        let mut any_hovered = false;

        let vis_tabs = !outer.intersect(self.canvas.clip_rect()).is_empty();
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

            if vis_tabs {
                let is_sel = *selected == idx;
                let (bg, fg) = if focused || hovered {
                    (self.theme.accent, self.theme.accent_text)
                } else if is_sel {
                    (self.theme.surface, self.theme.text)
                } else {
                    (self.theme.bg, self.theme.muted_text)
                };
                self.canvas.fill_rect(cell, bg);
                let (tw, th) = self.font.measure_line(title);
                let tx = cell.x0 + (cell.width() - tw) / 2;
                let ty = cell.y0 + (cell.height() - th) / 2;
                draw_text_line(self.font, self.canvas, tx, ty, title, fg, None);
            }
        }

        // Gliding 2px bottom indicator bar (matches upstream `tabs::slide`!)
        let sel = (*selected).min(titles.len().saturating_sub(1));
        let sel_x0 = outer.x0 + (sel as i32) * tab_w;
        let sel_x1 = if sel + 1 == titles.len() {
            outer.x1
        } else {
            sel_x0 + tab_w
        };
        let (ind_x, ind_w) = match self.anim.as_deref_mut() {
            Some(a) => {
                let ix = a.step_length(key, 0, sel_x0 as f32, Motion::REVEAL, Some(outer));
                let iw = a.step_length(
                    key,
                    1,
                    (sel_x1 - sel_x0) as f32,
                    Motion::REVEAL,
                    Some(outer),
                );
                ((ix + 0.5) as i32, (iw + 0.5) as i32)
            }
            None => (sel_x0, sel_x1 - sel_x0),
        };
        self.canvas
            .fill_rect(IRect::new(ind_x, outer.y1 - 2, ind_w, 2), self.theme.accent);

        Response {
            rect: outer,
            clicked: any_clicked,
            changed,
            focused: any_focused,
            hovered: any_hovered,
        }
    }

    /// Interactive horizontal slider with smooth thumb glide, supporting pointer drag/click,
    /// `Adjust` delta, and `Confirm` +10% cycling (matches `cpui::Slider`).
    pub fn slider(
        &mut self,
        width: i32,
        value: &mut i32,
        range: RangeInclusive<i32>,
    ) -> Response {
        let key = self.next_widget_key(b"slider");
        let min = *range.start();
        let max = (*range.end()).max(min + 1);
        let span = (max - min) as i64;
        *value = (*value).clamp(min, max);

        let h = 11;
        let rect = self.alloc_rect(width, h);
        let (focused, hovered, clicked) = self.next_focus_hit(rect);

        let mut changed = false;
        let mut dragging = false;
        let track_x0 = rect.x0 + 3;
        let track_w = (rect.width() - 6).max(1);

        if (self.input.pointer_down || self.input.pointer_clicked)
            && let Some((px, py)) = self.input.pointer
            && rect.contains(px, py)
        {
            dragging = true;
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
            let step = ((max - min) / 10).max(1);
            let next = if *value >= max {
                min
            } else {
                (*value + step).min(max)
            };
            *value = next;
            changed = true;
        }

        if focused || hovered {
            self.canvas.stroke_rect(rect, 1, self.theme.accent);
        }

        let track_y = rect.y0 + h / 2 - 1;
        let target_w = ((((*value - min) as i64) * (track_w as i64)) / span) as i32;
        let filled_w = match self.anim.as_deref_mut() {
            Some(a) if !dragging => {
                (a.step_length(key, 0, target_w as f32, Motion::DEFAULT, Some(rect)) + 0.5) as i32
            }
            Some(a) => {
                let _ = a.step_length(key, 0, target_w as f32, Motion::new(0.01), Some(rect));
                target_w
            }
            None => target_w,
        };

        self.canvas
            .fill_rect(IRect::new(track_x0, track_y, track_w, 3), self.theme.bar_bg);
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

    /// Compact embedded selector (`Label [< Value >]`) supporting click, `Confirm` cycle, and `Adjust` arrows (matches `cpui::Select`).
    pub fn select(
        &mut self,
        label: &str,
        options: &[&str],
        selected: &mut usize,
        width: i32,
    ) -> Response {
        let key = self.next_widget_key(b"sel");
        let h = (self.font.line_height() + 4).max(13);
        let rect = self.alloc_rect(width, h);
        let (focused, hovered, clicked) = self.next_focus_hit(rect);

        let n = options.len().max(1);
        *selected = (*selected).min(n - 1);
        let mut changed = false;

        if focused && self.adjust_delta != 0 {
            let next = ((*selected as i32 + self.adjust_delta).rem_euclid(n as i32)) as usize;
            if next != *selected {
                *selected = next;
                changed = true;
            }
        } else if clicked {
            // Left half of box steps backward on pointer click; right half / Confirm key steps forward.
            let step_back = self
                .input
                .pointer
                .is_some_and(|(px, _)| self.input.pointer_clicked && px < rect.x0 + rect.width() / 2);
            let next = if step_back {
                (*selected + n - 1) % n
            } else {
                (*selected + 1) % n
            };
            if next != *selected {
                *selected = next;
                changed = true;
            }
        }

        let hot = focused || hovered;
        let (lbl_w, th) = if label.is_empty() {
            (0, self.font.line_height())
        } else {
            let (w0, h0) = self.font.measure_line(label);
            (w0 + 4, h0)
        };
        if !label.is_empty() {
            let ty = rect.y0 + (h - th) / 2;
            draw_text_line(
                self.font,
                self.canvas,
                rect.x0,
                ty,
                label,
                self.theme.muted_text,
                None,
            );
        }

        let box_rect = IRect::new(rect.x0 + lbl_w, rect.y0, (width - lbl_w).max(24), h);
        let (bg, fg, bd) = if hot {
            (self.theme.accent, self.theme.accent_text, self.theme.border)
        } else {
            (self.theme.surface, self.theme.text, self.theme.border)
        };
        self.paint_box(box_rect, Some(bg), Some(bd), 1);

        // Animated slide-in micro-offset whenever selected index changes
        let anim_idx = match self.anim.as_deref_mut() {
            Some(a) => a.step_range(key, 0, *selected as f32, Motion::DEFAULT, Some(box_rect)),
            None => *selected as f32,
        };
        let slide_dx = (((*selected as f32) - anim_idx) * 6.0) as i32;

        let ty = box_rect.y0 + (h - th) / 2;
        draw_text_line(self.font, self.canvas, box_rect.x0 + 3, ty, "<", fg, None);
        draw_text_line(self.font, self.canvas, box_rect.x1 - 9, ty, ">", fg, None);

        if let Some(&opt) = options.get(*selected) {
            let (ow, _) = self.font.measure_line(opt);
            let ox = (box_rect.x0 + (box_rect.width() - ow) / 2 + slide_dx)
                .clamp(box_rect.x0 + 10, (box_rect.x1 - 10 - ow).max(box_rect.x0 + 10));
            draw_text_line(self.font, self.canvas, ox, ty, opt, fg, None);
        }

        Response {
            rect,
            clicked,
            changed,
            focused,
            hovered,
        }
    }

    /// Compact page switcher (`[<] 1 [2] 3 [>]`) with animated active page pill (matches `cpui::Pagination`).
    pub fn pagination(
        &mut self,
        current_page: &mut usize,
        total_pages: usize,
        width: i32,
    ) -> Response {
        let key = self.next_widget_key(b"page");
        let total = total_pages.max(1);
        *current_page = (*current_page).min(total - 1);
        let h = 12;
        let outer = self.alloc_rect(width, h);

        let btn_w = 13;
        let prev_rect = IRect::new(outer.x0, outer.y0, btn_w, h);
        let next_rect = IRect::new(outer.x1 - btn_w, outer.y0, btn_w, h);
        let (p_foc, p_hov, p_clk) = self.next_focus_hit(prev_rect);
        let (n_foc, n_hov, n_clk) = self.next_focus_hit(next_rect);

        let mut changed = false;
        if p_clk && *current_page > 0 {
            *current_page -= 1;
            changed = true;
        }
        if n_clk && *current_page + 1 < total {
            *current_page += 1;
            changed = true;
        }

        for (r, hot, sym) in [
            (prev_rect, p_foc || p_hov, "<"),
            (next_rect, n_foc || n_hov, ">"),
        ] {
            let (bg, fg) = if hot {
                (self.theme.accent, self.theme.accent_text)
            } else {
                (self.theme.surface, self.theme.text)
            };
            self.paint_box(r, Some(bg), Some(self.theme.border), 1);
            let (sw, sh) = self.font.measure_line(sym);
            draw_text_line(
                self.font,
                self.canvas,
                r.x0 + (r.width() - sw) / 2,
                r.y0 + (r.height() - sh) / 2,
                sym,
                fg,
                None,
            );
        }

        let mid_x0 = prev_rect.x1 + 2;
        let mid_w = (next_rect.x0 - 2 - mid_x0).max(12);
        let shown_pages = total.min(4);
        let start_page = (*current_page)
            .saturating_sub(shown_pages / 2)
            .min(total - shown_pages);
        let cell_w = mid_w / (shown_pages as i32);

        let rel_sel = (*current_page - start_page) as i32;
        let target_px = (mid_x0 + rel_sel * cell_w) as f32;
        let pill_x = match self.anim.as_deref_mut() {
            Some(a) => (a.step_length(key, 0, target_px, Motion::REVEAL, Some(outer)) + 0.5) as i32,
            None => mid_x0 + rel_sel * cell_w,
        };
        let pill = IRect::new(pill_x, outer.y0, cell_w, h);
        self.paint_box(pill, Some(self.theme.accent), Some(self.theme.border), 1);

        for i in 0..shown_pages {
            let p_idx = start_page + i;
            let cx0 = mid_x0 + (i as i32) * cell_w;
            let cell = IRect::new(cx0, outer.y0, cell_w, h);
            if self.input.pointer_clicked
                && self
                    .input
                    .pointer
                    .is_some_and(|(px, py)| cell.contains(px, py))
                && *current_page != p_idx
            {
                *current_page = p_idx;
                changed = true;
            }
            let mut num = FixedText::<6>::new();
            num.push_u32((p_idx + 1) as u32);
            let (tw, th) = self.font.measure_line(num.as_str());
            let tx = cx0 + (cell_w - tw) / 2;
            let ty = outer.y0 + (h - th) / 2;
            let mid = tx + tw / 2;
            let fg = if mid >= pill.x0 && mid < pill.x1 {
                self.theme.accent_text
            } else {
                self.theme.muted_text
            };
            draw_text_line(self.font, self.canvas, tx, ty, num.as_str(), fg, None);
        }

        Response {
            rect: outer,
            clicked: p_clk || n_clk || changed,
            changed,
            focused: p_foc || n_foc,
            hovered: p_hov || n_hov,
        }
    }

    /// Collapsible disclosure section with smoothly rotating chevron (`0° -> 90°`) and smoothly
    /// expanding/collapsing clipped body height (`0..=body_height`, matches `cpui::Collapsible`).
    pub fn collapsible(
        &mut self,
        title: &str,
        open: &mut bool,
        body_height: i32,
        f: impl FnOnce(&mut Ui<'_, ClippedCanvas<'_, C>>),
    ) -> Response {
        let key = self.next_widget_key(b"coll");
        let avail_w = self.available_rect().width();
        let hdr_h = (self.font.line_height() + 4).max(12);
        let hdr_rect = self.alloc_rect(avail_w, hdr_h);

        let (focused, hovered, clicked) = self.next_focus_hit(hdr_rect);
        if clicked {
            *open = !*open;
        }

        let dirty_est = IRect::new(hdr_rect.x0, hdr_rect.y0, avail_w, hdr_h + body_height + 2);
        let turn = match self.anim.as_deref_mut() {
            Some(a) => a.step_range(
                key,
                0,
                if *open { 1.0 } else { 0.0 },
                Motion::REVEAL,
                Some(dirty_est),
            ),
            None => {
                if *open {
                    1.0
                } else {
                    0.0
                }
            }
        };

        let (bg, fg) = if focused || hovered {
            (self.theme.accent, self.theme.accent_text)
        } else {
            (self.theme.surface, self.theme.text)
        };
        self.paint_box(hdr_rect, Some(bg), Some(self.theme.border), 1);

        draw_shapes_rotated(
            self.canvas,
            &IconName::ChevronRight.shapes(),
            hdr_rect.x0 + 2,
            hdr_rect.y0 + (hdr_h - 8) / 2,
            8,
            turn * 90.0,
            fg,
        );
        let (_, th) = self.font.measure_line(title);
        draw_text_line(
            self.font,
            self.canvas,
            hdr_rect.x0 + 13,
            hdr_rect.y0 + (hdr_h - th) / 2,
            title,
            fg,
            None,
        );

        let vis_h = ((body_height as f32) * turn + 0.5) as i32;
        if vis_h > 0 {
            // Allocate animated height without adding extra parent gap between header and body.
            let body_outer = IRect::new(hdr_rect.x0, self.cursor_y, avail_w, vis_h);
            self.cursor_y = body_outer.y1;
            self.canvas.fill_rect(body_outer, self.theme.bg);
            self.canvas.stroke_rect(body_outer, 1, self.theme.border);

            let inner_clip = IRect {
                x0: body_outer.x0 + 3,
                y0: body_outer.y0 + 2,
                x1: (body_outer.x1 - 3).max(body_outer.x0 + 3),
                y1: (body_outer.y1 - 1).max(body_outer.y0 + 2),
            };
            let full_virtual = IRect::new(
                inner_clip.x0,
                inner_clip.y0,
                inner_clip.width(),
                (body_height - 3).max(1),
            );
            let mut clipped = ClippedCanvas::new(self.canvas, inner_clip);
            let child_input = if *open { self.input } else { Input::default() };
            let mut child_ui = Ui {
                canvas: &mut clipped,
                anim: self.anim.as_deref_mut(),
                font: self.font,
                bounds: full_virtual,
                cursor_x: full_virtual.x0,
                cursor_y: full_virtual.y0,
                direction: Axis::Col,
                gap: 2,
                has_child: false,
                theme: self.theme,
                input: child_input,
                focus_index: if *open { self.focus_index } else { usize::MAX },
                focus_cursor: self.focus_cursor,
                adjust_delta: if *open { self.adjust_delta } else { 0 },
                anim_seq: self.anim_seq,
            };
            f(&mut child_ui);
            if *open {
                self.focus_cursor = child_ui.focus_cursor;
            }
            self.anim_seq = child_ui.anim_seq;
        }

        Response {
            rect: hdr_rect,
            clicked,
            changed: clicked,
            focused,
            hovered,
        }
    }

    /// Accordion section where opening `index` automatically closes any other open section in sync (matches `cpui::Accordion`).
    pub fn accordion_item(
        &mut self,
        index: usize,
        active: &mut Option<usize>,
        title: &str,
        body_height: i32,
        f: impl FnOnce(&mut Ui<'_, ClippedCanvas<'_, C>>),
    ) -> Response {
        let mut is_open = *active == Some(index);
        let resp = self.collapsible(title, &mut is_open, body_height, f);
        if resp.changed {
            *active = if is_open { Some(index) } else { None };
        }
        resp
    }

    /// Hierarchical tree node row with indentation, animated disclosure arrow, and folder/file icon (matches `cpui::Tree`).
    pub fn tree_item(
        &mut self,
        depth: usize,
        label: &str,
        has_children: bool,
        expanded: &mut bool,
        selected: bool,
    ) -> Response {
        let key = self.next_widget_key(b"tree");
        let avail_w = self.available_rect().width();
        let h = (self.font.line_height() + 3).max(11);
        let rect = self.alloc_rect(avail_w, h);
        let (focused, hovered, clicked) = self.next_focus_hit(rect);
        if clicked && has_children {
            *expanded = !*expanded;
        }

        let turn = match self.anim.as_deref_mut() {
            Some(a) => a.step_range(
                key,
                0,
                if *expanded { 1.0 } else { 0.0 },
                Motion::REVEAL,
                Some(rect),
            ),
            None => {
                if *expanded {
                    1.0
                } else {
                    0.0
                }
            }
        };

        let (bg, fg) = if focused || hovered || selected {
            (self.theme.accent, self.theme.accent_text)
        } else {
            (self.theme.bg, self.theme.text)
        };
        self.canvas.fill_rect(rect, bg);

        let indent = rect.x0 + 2 + (depth as i32) * 8;
        let iy = rect.y0 + (h - 9).max(0) / 2;
        if has_children {
            draw_shapes_rotated(
                self.canvas,
                &IconName::ChevronRight.shapes(),
                indent,
                iy,
                8,
                turn * 90.0,
                fg,
            );
            let folder_shapes = if *expanded {
                IconName::FolderOpen.shapes()
            } else {
                IconName::Folder.shapes()
            };
            draw_shapes_rotated(self.canvas, &folder_shapes, indent + 9, iy, 9, 0.0, fg);
        } else {
            draw_shapes_rotated(
                self.canvas,
                &IconName::FileCode.shapes(),
                indent + 6,
                iy,
                9,
                0.0,
                fg,
            );
        }

        let text_x = indent + if has_children { 20 } else { 17 };
        let (_, th) = self.font.measure_line(label);
        draw_text_line(
            self.font,
            self.canvas,
            text_x,
            rect.y0 + (h - th) / 2,
            label,
            fg,
            None,
        );

        Response {
            rect,
            clicked,
            changed: clicked,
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

    /// Animated 240° circular arc dial gauge (`0..=100%`) with spring-eased needle and digital readout.
    pub fn gauge(&mut self, size: i32, percent: u8, label: &str) -> IRect {
        let key = self.next_widget_key(b"gauge");
        let sz = size.max(24);
        let rect = self.alloc_rect(sz, sz);
        if rect.intersect(self.canvas.clip_rect()).is_empty() {
            return rect;
        }

        let pct = percent.min(100) as f32;
        let shown_pct = match self.anim.as_deref_mut() {
            Some(a) => a
                .step_length(key, 0, pct, Motion::SPRING, Some(rect))
                .clamp(0.0, 105.0),
            None => pct,
        };

        let cx = rect.x0 as f32 + (sz as f32) * 0.5;
        let cy = rect.y0 as f32 + (sz as f32) * 0.52;
        let r = (sz as f32) * 0.42;

        // Track arc (150° .. 390° = 240° sweep)
        draw_gauge_arc(self.canvas, rect, (cx, cy), r, 150.0, 390.0, self.theme.border);
        let active_end = 150.0 + 240.0 * (shown_pct / 100.0).clamp(0.0, 1.0);
        if active_end > 151.0 {
            draw_gauge_arc(
                self.canvas,
                rect,
                (cx, cy),
                r - 1.0,
                150.0,
                active_end,
                self.theme.bar_fg,
            );
        }

        // Needle from center toward `active_end`
        let rad = active_end * (PI / 180.0);
        let nx = cx + (r - 3.0) * libm::cosf(rad);
        let ny = cy + (r - 3.0) * libm::sinf(rad);
        draw_gauge_line(self.canvas, rect, (cx, cy), (nx, ny), self.theme.accent);
        self.canvas
            .fill_rect(IRect::new(cx as i32 - 1, cy as i32 - 1, 3, 3), self.theme.text);

        if !label.is_empty() {
            let (tw, th) = self.font.measure_line(label);
            let tx = rect.x0 + (sz - tw) / 2;
            let ty = (rect.y1 - th - 1).max(rect.y0);
            draw_text_line(self.font, self.canvas, tx, ty, label, self.theme.text, None);
        }
        rect
    }

    /// Horizontal step progress indicator (`[1]--[2]--[3]`, matches `cpui::Steps`).
    pub fn steps(&mut self, labels: &[&str], current: usize, width: i32) -> IRect {
        let key = self.next_widget_key(b"steps");
        let rect = self.alloc_rect(width, 11);
        if labels.is_empty() {
            return rect;
        }
        let anim_cur = match self.anim.as_deref_mut() {
            Some(a) => a.step_range(key, 0, current as f32, Motion::REVEAL, Some(rect)),
            None => current as f32,
        };
        let n = labels.len() as i32;
        let slot_w = width / n;
        for (i, &lbl) in labels.iter().enumerate() {
            let x0 = rect.x0 + (i as i32) * slot_w;
            let lit = ((anim_cur + 1.0) - (i as f32)).clamp(0.0, 1.0);
            let (bg, fg) = if self.theme.is_mono() {
                if i <= current {
                    (self.theme.accent, self.theme.accent_text)
                } else {
                    (self.theme.surface, self.theme.muted_text)
                }
            } else {
                (
                    self.theme.surface.lerp(self.theme.accent, lit),
                    self.theme.muted_text.lerp(self.theme.accent_text, lit),
                )
            };
            let pill_w = (slot_w - 3).max(8);
            let pill_h = (self.font.line_height() + 4).max(11);
            let pill = IRect::new(x0, rect.y0, pill_w, pill_h);
            self.canvas.fill_rect(pill, bg);
            self.canvas.stroke_rect(pill, 1, self.theme.border);
            let (tw, th) = self.font.measure_line(lbl);
            let tx = pill.x0 + (pill.width() - tw).max(0) / 2;
            let ty = pill.y0 + (pill.height() - th) / 2;
            draw_text_line(self.font, self.canvas, tx, ty, lbl, fg, None);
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
        let max_cell_px = (col_w - 5).max(0);
        let fh = self.font.line_height();
        let hdr_rect = IRect::new(rect.x0 + 1, rect.y0 + 1, width - 2, row_height - 1);
        self.canvas.fill_rect(hdr_rect, self.theme.bg);
        for (c, &h_txt) in headers.iter().enumerate() {
            let cx = rect.x0 + 3 + (c as i32) * col_w;
            let cy = hdr_rect.y0 + (hdr_rect.height() - fh).max(0) / 2;
            draw_text_line(
                self.font,
                self.canvas,
                cx,
                cy,
                clip_text_px(self.font, h_txt, max_cell_px),
                self.theme.muted_text,
                None,
            );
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
                    let cy = r_rect.y0 + (r_rect.height() - fh).max(0) / 2;
                    draw_text_line(
                        self.font,
                        self.canvas,
                        cx,
                        cy,
                        clip_text_px(self.font, cell, max_cell_px),
                        self.theme.text,
                        None,
                    );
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

    /// Virtualized scrollable list with automatic smooth pixel-gliding scroll & selection bar
    /// when [`crate::Animator`] is attached, plus automatic right-edge scrollbar thumb!
    pub fn list(
        &mut self,
        items: &[&str],
        scroll_offset: usize,
        selected: usize,
        visible_rows: usize,
        item_height: i32,
        width: Option<i32>,
    ) -> (Response, Option<usize>) {
        let key = self.next_widget_key(b"list");
        let avail = self.available_rect();
        let w = width.unwrap_or_else(|| avail.width());
        let h = (visible_rows as i32) * item_height;
        let rect = self.alloc_rect(w, h);

        self.canvas.fill_rect(rect, self.theme.surface);
        self.canvas.stroke_rect(rect, 1, self.theme.border);

        let item_h = item_height.max(1);
        let target_scroll_px = (scroll_offset as i32) * item_h;
        let target_sel_px = (selected as i32) * item_h;

        let (scroll_px, sel_px) = match self.anim.as_deref_mut() {
            Some(a) => {
                let sp = a.step_length(key, 0, target_scroll_px as f32, Motion::GLIDE, Some(rect));
                let sl = a.step_length(key, 1, target_sel_px as f32, Motion::DEFAULT, Some(rect));
                ((sp + 0.5) as i32, (sl + 0.5) as i32)
            }
            None => (target_scroll_px, target_sel_px),
        };

        let inner = IRect {
            x0: rect.x0 + 1,
            y0: rect.y0 + 1,
            x1: (rect.x1 - 1).max(rect.x0 + 1),
            y1: (rect.y1 - 1).max(rect.y0 + 1),
        };
        let has_scrollbar = items.len() > visible_rows && inner.width() > 16;
        let content_w = if has_scrollbar {
            inner.width() - 3
        } else {
            inner.width()
        };

        let mut clicked_item = None;
        let first_idx = (scroll_px / item_h).max(0) as usize;
        let last_idx = ((scroll_px + inner.height() + item_h - 1) / item_h)
            .max(0)
            .min(items.len() as i32) as usize;

        let mut clipped = ClippedCanvas::new(self.canvas, inner);

        // Draw gliding selection highlight bar inside clipped viewport
        if !items.is_empty() {
            let sel_bar = IRect::new(
                inner.x0,
                inner.y0 + sel_px - scroll_px,
                content_w,
                item_h - 1,
            );
            clipped.fill_rect(sel_bar, self.theme.accent);

            for (idx, &raw_item) in items
                .iter()
                .enumerate()
                .take(last_idx)
                .skip(first_idx)
            {
                let row_y = inner.y0 + (idx as i32) * item_h - scroll_px;
                let row_rect = IRect::new(inner.x0, row_y, content_w, item_h - 1);
                let hit_rect = row_rect.intersect(inner);
                if self.input.pointer_clicked
                    && !hit_rect.is_empty()
                    && self
                        .input
                        .pointer
                        .is_some_and(|(px, py)| hit_rect.contains(px, py))
                {
                    clicked_item = Some(idx);
                }
                if row_rect.intersect(clipped.clip_rect()).is_empty() {
                    continue;
                }
                let mid_y = row_y + (item_h - 1) / 2;
                let over_sel = mid_y >= sel_bar.y0 && mid_y < sel_bar.y1;
                let fg = if over_sel {
                    self.theme.accent_text
                } else {
                    self.theme.text
                };
                let ty = row_rect.y0 + (row_rect.height() - self.font.line_height()).max(0) / 2;
                let max_text_w = (row_rect.width() - 6).max(0);
                let clipped_item = clip_text_px(self.font, raw_item, max_text_w);
                draw_text_line(self.font, &mut clipped, row_rect.x0 + 3, ty, clipped_item, fg, None);
            }
        }

        if has_scrollbar {
            let total_px = ((items.len() as i32) * item_h).max(1);
            let track_h = inner.height().max(4);
            let thumb_h = ((track_h * track_h) / total_px).clamp(4, track_h);
            let max_scroll = (total_px - track_h).max(1);
            let thumb_y = inner.y0
                + ((scroll_px.clamp(0, max_scroll) * (track_h - thumb_h)) / max_scroll);
            self.canvas.fill_rect(
                IRect::new(inner.x1 - 2, thumb_y, 2, thumb_h),
                self.theme.border,
            );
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

    /// Floating notification toast overlay that smoothly slides in from the bottom edge of `screen`
    /// (`Motion::SPRING`) while `open == true` and slides back out when dismissed (matches `cpui::Toasts`).
    pub fn toast(&mut self, open: bool, tone: Tone, title: &str, screen: IRect) -> IRect {
        let key = self.next_widget_key(b"toast");
        let fh = self.font.line_height();
        let h = (fh + 6).max(14);
        let margin_x = if screen.width() <= 132 { 3 } else { 12 };
        let w = (screen.width() - margin_x * 2).clamp(48, 220);
        let x0 = screen.x0 + (screen.width() - w) / 2;
        let rest_y = screen.y1 - h - 2;
        let full_travel_rect = IRect::new(x0, rest_y - 3, w, h + 6);

        let shown = match self.anim.as_deref_mut() {
            Some(a) => a.fade(key, 0, open, Motion::SPRING, Some(full_travel_rect)),
            None => {
                if open {
                    1.0
                } else {
                    0.0
                }
            }
        };
        if !open && shown <= 0.01 {
            return IRect::EMPTY;
        }

        let slide_off = (((h + 3) as f32) * (1.0 - shown) + 0.5) as i32;
        let rect = IRect::new(x0, rest_y + slide_off, w, h);
        let (bg, fg, border) = self.theme.tone_colors(tone);
        self.paint_box(rect, Some(bg), Some(border), 1);
        self.canvas
            .fill_rect(IRect::new(rect.x0, rect.y0, 3, rect.height()), border);

        let icon_shapes = match tone {
            Tone::Success => IconName::Check.shapes(),
            Tone::Warning => IconName::Warning.shapes(),
            Tone::Danger => IconName::Error.shapes(),
            Tone::Info | Tone::Neutral => IconName::Bell.shapes(),
        };
        draw_shapes_rotated(
            self.canvas,
            &icon_shapes,
            rect.x0 + 5,
            rect.y0 + (h - 8) / 2,
            8,
            0.0,
            fg,
        );

        let max_w = (rect.width() - 18).max(0);
        let clipped_txt = clip_text_px(self.font, title, max_w);
        draw_text_line(
            self.font,
            self.canvas,
            rect.x0 + 16,
            rect.y0 + (h - fh).max(0) / 2,
            clipped_txt,
            fg,
            None,
        );
        rect
    }

    /// Centered modal confirmation dialog overlay with animated pop-in reveal and `[NO]` / `[OK]` actions (matches `cpui::Ui::dialog`).
    pub fn dialog(
        &mut self,
        open: &mut bool,
        title: &str,
        message: &str,
        screen: IRect,
    ) -> DialogAction {
        let key = self.next_widget_key(b"dlg");
        let w = (screen.width() - 12).clamp(80, 210);
        let h = if screen.height() <= 68 { 46 } else { 62 };
        let x0 = screen.x0 + (screen.width() - w) / 2;
        let rest_y = screen.y0 + (screen.height() - h) / 2;
        let dirty_zone = IRect::new(x0 - 2, rest_y - 2, w + 4, h + 10);

        let shown = match self.anim.as_deref_mut() {
            Some(a) => a.fade(key, 0, *open, Motion::REVEAL, Some(dirty_zone)),
            None => {
                if *open {
                    1.0
                } else {
                    0.0
                }
            }
        };
        if !*open && shown <= 0.01 {
            return DialogAction::None;
        }

        let dy = (6.0 * (1.0 - shown) + 0.5) as i32;
        let rect = IRect::new(x0, rest_y + dy, w, h);

        // Drop shadow + modal card frame
        self.canvas.fill_rect(
            IRect::new(rect.x0 + 2, rect.y0 + 2, rect.width(), rect.height()),
            self.theme.bg,
        );
        self.paint_box(rect, Some(self.theme.surface), Some(self.theme.accent), 1);

        let fh = self.font.line_height();
        draw_text_line(
            self.font,
            self.canvas,
            rect.x0 + 5,
            rect.y0 + 3,
            title,
            self.theme.text,
            None,
        );
        self.canvas
            .draw_hline(rect.x0 + 3, rect.y0 + fh + 5, rect.width() - 6, self.theme.border);
        draw_text_wrapped(
            self.font,
            self.canvas,
            rect.x0 + 5,
            rect.y0 + fh + 8,
            (rect.width() - 10).max(16),
            message,
            self.theme.muted_text,
        );

        let mut action = DialogAction::None;
        let btn_h = (fh + 4).max(11);
        let btn_y = rect.y1 - btn_h - 3;
        let btn_w = (self.font.measure_line("确认").0 + 10).max(30);
        let cancel_r = IRect::new(rect.x1 - btn_w * 2 - 8, btn_y, btn_w, btn_h);
        let ok_r = IRect::new(rect.x1 - btn_w - 4, btn_y, btn_w, btn_h);

        if *open {
            let (c_foc, c_hov, c_clk) = self.next_focus_hit(cancel_r);
            let (o_foc, o_hov, o_clk) = self.next_focus_hit(ok_r);

            for (r, hot, primary, txt) in [
                (cancel_r, c_foc || c_hov, false, "NO"),
                (ok_r, o_foc || o_hov, true, "OK"),
            ] {
                let (bg, fg) = if hot || primary {
                    (self.theme.accent, self.theme.accent_text)
                } else {
                    (self.theme.bg, self.theme.text)
                };
                self.paint_box(r, Some(bg), Some(self.theme.border), 1);
                let (tw, th) = self.font.measure_line(txt);
                draw_text_line(
                    self.font,
                    self.canvas,
                    r.x0 + (r.width() - tw) / 2,
                    r.y0 + (r.height() - th) / 2,
                    txt,
                    fg,
                    None,
                );
            }

            if c_clk {
                *open = false;
                action = DialogAction::Cancelled;
            } else if o_clk {
                *open = false;
                action = DialogAction::Confirmed;
            }
        }
        action
    }
}

fn draw_gauge_line<C: Canvas + ?Sized>(
    canvas: &mut C,
    bounds: IRect,
    p0: (f32, f32),
    p1: (f32, f32),
    color: Color,
) {
    let shape = Shape::Line { from: p0, to: p1 };
    if let Shape::Line { from, to } = shape {
        let mut x0 = (from.0 + 0.5) as i32;
        let mut y0 = (from.1 + 0.5) as i32;
        let x1 = (to.0 + 0.5) as i32;
        let y1 = (to.1 + 0.5) as i32;
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let clip = bounds.intersect(canvas.clip_rect());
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
    }
}

fn draw_gauge_arc<C: Canvas + ?Sized>(
    canvas: &mut C,
    bounds: IRect,
    center: (f32, f32),
    radius: f32,
    start_deg: f32,
    end_deg: f32,
    color: Color,
) {
    let steps = (((end_deg - start_deg).abs() * 0.16) as i32).clamp(8, 32);
    let step_rad = ((end_deg - start_deg) / (steps as f32)) * (PI / 180.0);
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
        draw_gauge_line(canvas, bounds, prev, cur, color);
        prev = cur;
    }
}

fn clip_text_px<'a>(font: &dyn TextFont, s: &'a str, max_px: i32) -> &'a str {
    if max_px <= 0 {
        return "";
    }
    let mut w = 0i32;
    for (byte_idx, ch) in s.char_indices() {
        let adv = font.char_advance(ch);
        if w + adv > max_px {
            return &s[..byte_idx];
        }
        w += adv;
    }
    s
}
