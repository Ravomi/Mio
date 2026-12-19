//! Desktop OS host PAL (`feature = "os"`) powered by `winit` + `softbuffer`.
//!
//! Provides:
//! - [`OsFramebuffer`]: multi-format desktop surface implementing [`DisplaySink<Xrgb8888>`],
//!   [`DisplaySink<Rgb565>`], and [`MonoPageSink`] simultaneously so the exact same `#![no_std]`
//!   UI code can be hot-switched between 1-bit OLED, 16-bit SPI TFT, and 32-bit MPU/Desktop modes,
//!   complete with dirty-rectangle inspection overlay and zero-dependency PNG screenshot export.
//! - [`OsPal`]: desktop [`Pal`] implementation with monotonic `Instant` timer and event queue.
//! - [`run_window`]: cross-platform Wayland / X11 / Windows / macOS interactive simulator host.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::fs::File;
use std::io::{self, Write};
use std::num::NonZeroU32;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use crate::IRect;
use crate::pal::{Pal, PalEvent};
use crate::pixel::{Rgb565, Xrgb8888};
use crate::render::{DisplaySink, MonoPageSink};

/// Multi-tier desktop virtual display surface (`MonoPageSink` + `DisplaySink<Rgb565>` + `DisplaySink<Xrgb8888>`).
pub struct OsFramebuffer {
    width: i32,
    height: i32,
    pixels: Vec<u32>,
    mono_pages: Vec<u8>,
    last_dirty: Vec<IRect>,
}

impl OsFramebuffer {
    /// Creates an `OsFramebuffer` of `width × height` physical pixels.
    pub fn new(width: i32, height: i32) -> Self {
        let w = width.max(1) as usize;
        let h = height.max(1) as usize;
        let pages = h.div_ceil(8);
        Self {
            width: w as i32,
            height: h as i32,
            pixels: vec![0x0010_131A; w * h],
            mono_pages: vec![0u8; pages * w],
            last_dirty: Vec::new(),
        }
    }

    /// Resizes the virtual panel geometry and clears buffers.
    pub fn resize_panel(&mut self, width: i32, height: i32) {
        if self.width == width && self.height == height {
            return;
        }
        *self = Self::new(width, height);
    }

    /// Virtual panel bounds (`0..width × 0..height`).
    #[inline]
    pub const fn bounds(&self) -> IRect {
        IRect::new(0, 0, self.width, self.height)
    }

    /// Virtual panel width in physical pixels.
    #[inline]
    pub const fn width(&self) -> i32 {
        self.width
    }

    /// Virtual panel height in physical pixels.
    #[inline]
    pub const fn height(&self) -> i32 {
        self.height
    }

    /// Raw `0x00RRGGBB` pixel buffer (`width * height` elements).
    #[inline]
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    /// Rectangles flushed since the last [`clear_dirty_overlay`](Self::clear_dirty_overlay) call.
    #[inline]
    pub fn flushed_rects(&self) -> &[IRect] {
        &self.last_dirty
    }

    /// Clears the recorded dirty-rect list before starting a new frame.
    #[inline]
    pub fn clear_dirty_overlay(&mut self) {
        self.last_dirty.clear();
    }

    /// Computes centered integer-scaled viewport `(offset_x, offset_y, scale)` inside a host window.
    pub fn viewport_in_window(&self, win_w: u32, win_h: u32) -> (i32, i32, u32) {
        let pw = (self.width.max(1)) as u32;
        let ph = (self.height.max(1)) as u32;
        let scale_x = (win_w / pw).max(1);
        let scale_y = (win_h / ph).max(1);
        let scale = scale_x.min(scale_y).max(1);
        let scaled_w = (pw * scale) as i32;
        let scaled_h = (ph * scale) as i32;
        let off_x = ((win_w as i32) - scaled_w) / 2;
        let off_y = ((win_h as i32) - scaled_h) / 2;
        (off_x, off_y, scale)
    }

    /// Maps window physical cursor coordinates `(wx, wy)` to virtual panel coordinates.
    pub fn map_window_point(&self, wx: f64, wy: f64, win_w: u32, win_h: u32) -> (i32, i32) {
        let (off_x, off_y, scale) = self.viewport_in_window(win_w, win_h);
        let s = scale.max(1) as i32;
        let px = ((wx as i32) - off_x).div_euclid(s).clamp(0, self.width - 1);
        let py = ((wy as i32) - off_y).div_euclid(s).clamp(0, self.height - 1);
        (px, py)
    }

    /// Blits the virtual panel centered and crisp nearest-neighbor upscaled into a `softbuffer`
    /// `0x00RRGGBB` destination slice (`win_w * win_h`), optionally outlining flushed dirty rects.
    pub fn blit_to_window(
        &self,
        dst: &mut [u32],
        win_w: u32,
        win_h: u32,
        show_dirty_overlay: bool,
    ) {
        let ww = win_w as usize;
        let wh = win_h as usize;
        if dst.len() < ww * wh || ww == 0 || wh == 0 {
            return;
        }
        // Subtle dark slate bezel around the emulated hardware panel
        dst[..ww * wh].fill(0x000A_0D12);

        let (off_x, off_y, scale) = self.viewport_in_window(win_w, win_h);
        let s = scale as i32;
        let pw = self.width;
        let ph = self.height;

        // Subtle 1px outer hardware bezel around the screen
        let bezel = IRect::new(off_x - 2, off_y - 2, pw * s + 4, ph * s + 4)
            .intersect(IRect::new(0, 0, win_w as i32, win_h as i32));
        for by in bezel.y0..bezel.y1 {
            let row = (by as usize) * ww;
            dst[row + (bezel.x0 as usize)..row + (bezel.x1 as usize)].fill(0x0024_2E3E);
        }

        for py in 0..ph {
            let src_row = (py as usize) * (pw as usize);
            for sy in 0..s {
                let wy = off_y + py * s + sy;
                if wy < 0 || wy >= (win_h as i32) {
                    continue;
                }
                let dst_row = (wy as usize) * ww;
                for px in 0..pw {
                    let color = self.pixels[src_row + (px as usize)];
                    let wx0 = (off_x + px * s).max(0);
                    let wx1 = (off_x + (px + 1) * s).min(win_w as i32);
                    if wx0 < wx1 {
                        dst[dst_row + (wx0 as usize)..dst_row + (wx1 as usize)].fill(color);
                    }
                }
            }
        }

        if show_dirty_overlay {
            for &r in &self.last_dirty {
                let wr = IRect::new(
                    off_x + r.x0 * s,
                    off_y + r.y0 * s,
                    r.width() * s,
                    r.height() * s,
                )
                .intersect(IRect::new(0, 0, win_w as i32, win_h as i32));
                stroke_u32_rect(dst, ww, wr, 0x00F5_9E0B);
            }
        }
    }

    /// Exports the current virtual panel (upscaled by `scale`) to a standard 24-bit RGB PNG file.
    pub fn save_png(
        &self,
        path: impl AsRef<Path>,
        scale: u32,
        show_dirty_overlay: bool,
    ) -> io::Result<()> {
        let s = scale.max(1);
        let out_w = (self.width as u32) * s;
        let out_h = (self.height as u32) * s;
        let mut buf = vec![0u32; (out_w * out_h) as usize];
        self.blit_to_window(&mut buf, out_w, out_h, show_dirty_overlay);
        write_png_xrgb(path.as_ref(), out_w, out_h, &buf)
    }
}

fn stroke_u32_rect(dst: &mut [u32], stride: usize, r: IRect, color: u32) {
    if r.is_empty() {
        return;
    }
    let x0 = r.x0 as usize;
    let x1 = r.x1 as usize;
    let y0 = r.y0 as usize;
    let y1 = (r.y1 - 1) as usize;
    dst[y0 * stride + x0..y0 * stride + x1].fill(color);
    dst[y1 * stride + x0..y1 * stride + x1].fill(color);
    for y in (r.y0 as usize)..(r.y1 as usize) {
        dst[y * stride + x0] = color;
        dst[y * stride + x1 - 1] = color;
    }
}

impl DisplaySink<Xrgb8888> for OsFramebuffer {
    type Error = Infallible;

    fn flush(&mut self, rect: IRect, pixels: &[Xrgb8888]) -> Result<(), Self::Error> {
        let clipped = rect.intersect(self.bounds());
        if clipped.is_empty() {
            return Ok(());
        }
        let src_w = rect.width() as usize;
        if pixels.len() < src_w.saturating_mul(rect.height() as usize) {
            return Ok(());
        }
        let dst_w = self.width as usize;
        let x_skip = (clipped.x0 - rect.x0) as usize;
        let copy_w = clipped.width() as usize;

        for y in clipped.y0..clipped.y1 {
            let src_row = (y - rect.y0) as usize;
            let src_off = src_row * src_w + x_skip;
            let dst_off = (y as usize) * dst_w + (clipped.x0 as usize);
            for i in 0..copy_w {
                self.pixels[dst_off + i] = pixels[src_off + i].0 & 0x00FF_FFFF;
            }
        }
        self.last_dirty.push(clipped);
        Ok(())
    }
}

impl DisplaySink<Rgb565> for OsFramebuffer {
    type Error = Infallible;

    fn flush(&mut self, rect: IRect, pixels: &[Rgb565]) -> Result<(), Self::Error> {
        let clipped = rect.intersect(self.bounds());
        if clipped.is_empty() {
            return Ok(());
        }
        let src_w = rect.width() as usize;
        if pixels.len() < src_w.saturating_mul(rect.height() as usize) {
            return Ok(());
        }
        let dst_w = self.width as usize;
        let x_skip = (clipped.x0 - rect.x0) as usize;
        let copy_w = clipped.width() as usize;

        for y in clipped.y0..clipped.y1 {
            let src_row = (y - rect.y0) as usize;
            let src_off = src_row * src_w + x_skip;
            let dst_off = (y as usize) * dst_w + (clipped.x0 as usize);
            for i in 0..copy_w {
                let raw = pixels[src_off + i].0;
                let r5 = ((raw >> 11) & 0x1F) as u32;
                let g6 = ((raw >> 5) & 0x3F) as u32;
                let b5 = (raw & 0x1F) as u32;
                let r8 = (r5 * 255 + 15) / 31;
                let g8 = (g6 * 255 + 31) / 63;
                let b8 = (b5 * 255 + 15) / 31;
                self.pixels[dst_off + i] = (r8 << 16) | (g8 << 8) | b8;
            }
        }
        self.last_dirty.push(clipped);
        Ok(())
    }
}

impl MonoPageSink for OsFramebuffer {
    type Error = Infallible;

    fn flush_page(&mut self, page: u8, x0: i32, bytes: &[u8]) -> Result<(), Self::Error> {
        let max_pages = (self.height.max(0) as usize).div_ceil(8);
        if (page as usize) >= max_pages || bytes.is_empty() {
            return Ok(());
        }
        let x1 = x0.saturating_add(bytes.len().min(i32::MAX as usize) as i32);
        let cx0 = x0.max(0);
        let cx1 = x1.min(self.width);
        if cx0 >= cx1 {
            return Ok(());
        }
        let w = self.width as usize;
        let start = (cx0 - x0) as usize;
        let len = (cx1 - cx0) as usize;
        let page_base = (page as usize) * w + (cx0 as usize);
        self.mono_pages[page_base..page_base + len].copy_from_slice(&bytes[start..start + len]);

        let y0 = (page as i32) * 8;
        let y1 = (y0 + 8).min(self.height);
        for col in cx0..cx1 {
            let col_byte = self.mono_pages[(page as usize) * w + (col as usize)];
            for py in y0..y1 {
                let bit = (col_byte >> (py - y0)) & 1;
                // Crisp cyan-white 1.3" OLED phosphor aesthetic
                self.pixels[(py as usize) * w + (col as usize)] = if bit != 0 {
                    0x00B4_F5FF
                } else {
                    0x000C_1016
                };
            }
        }
        self.last_dirty
            .push(IRect::new(cx0, y0, cx1 - cx0, y1 - y0));
        Ok(())
    }
}

/// Desktop OS [`Pal`] implementation backed by [`OsFramebuffer`], `Instant` (or deterministic virtual clock), and an event queue.
pub struct OsPal {
    fb: OsFramebuffer,
    epoch: Instant,
    virtual_ms: Option<u32>,
    events: VecDeque<PalEvent>,
}

impl OsPal {
    /// Creates a new desktop PAL with an initial virtual panel size `(width, height)`.
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            fb: OsFramebuffer::new(width, height),
            epoch: Instant::now(),
            virtual_ms: None,
            events: VecDeque::with_capacity(32),
        }
    }

    /// Creates a deterministic desktop PAL driven by a virtual millisecond clock starting at `initial_ms`.
    pub fn new_virtual(width: i32, height: i32, initial_ms: u32) -> Self {
        Self {
            fb: OsFramebuffer::new(width, height),
            epoch: Instant::now(),
            virtual_ms: Some(initial_ms),
            events: VecDeque::with_capacity(32),
        }
    }

    /// Sets the deterministic virtual clock timestamp in milliseconds.
    #[inline]
    pub fn set_virtual_ms(&mut self, now_ms: u32) {
        self.virtual_ms = Some(now_ms);
    }

    /// Advances the deterministic virtual clock by `delta_ms` (wrapping).
    #[inline]
    pub fn advance_ms(&mut self, delta_ms: u32) {
        let cur = self.virtual_ms.unwrap_or(0);
        self.virtual_ms = Some(cur.wrapping_add(delta_ms));
    }

    /// Pushes a synthetic or window-translated [`PalEvent`] into the queue.
    #[inline]
    pub fn push_event(&mut self, event: PalEvent) {
        self.events.push_back(event);
    }

    /// Immutable access to the virtual display surface.
    #[inline]
    pub fn framebuffer(&self) -> &OsFramebuffer {
        &self.fb
    }

    /// Switches the virtual panel resolution and queues a full [`PalEvent::RedrawRequested`].
    pub fn set_panel_size(&mut self, width: i32, height: i32) {
        self.fb.resize_panel(width, height);
        self.events.push_back(PalEvent::RedrawRequested);
    }
}

impl Pal for OsPal {
    type Display = OsFramebuffer;
    type InputError = Infallible;

    #[inline]
    fn screen_bounds(&self) -> IRect {
        self.fb.bounds()
    }

    #[inline]
    fn display(&mut self) -> &mut Self::Display {
        &mut self.fb
    }

    #[inline]
    fn now_ms(&self) -> u32 {
        self.virtual_ms
            .unwrap_or_else(|| self.epoch.elapsed().as_millis() as u32)
    }

    #[inline]
    fn poll_event(&mut self) -> Result<Option<PalEvent>, Self::InputError> {
        Ok(self.events.pop_front())
    }
}

/// Window creation settings for [`run_window`].
#[derive(Debug, Clone)]
pub struct OsWindowConfig {
    pub title: String,
    pub window_width: u32,
    pub window_height: u32,
    pub frame_interval: Duration,
    pub show_dirty_overlay: bool,
}

impl Default for OsWindowConfig {
    fn default() -> Self {
        Self {
            title: String::from("mio-embedded // OS Simulator"),
            window_width: 720,
            window_height: 520,
            frame_interval: Duration::from_millis(16),
            show_dirty_overlay: false,
        }
    }
}

/// Control handle exposed to the per-frame callback inside [`run_window`].
pub struct WindowContext<'a> {
    window: &'a Window,
    pub show_dirty_overlay: &'a mut bool,
    exit: &'a mut bool,
}

impl WindowContext<'_> {
    /// Updates the OS window title bar dynamically (e.g. showing live flush byte counts).
    pub fn set_title(&self, title: &str) {
        self.window.set_title(title);
    }

    /// Requests the OS event loop to close cleanly after presenting this frame.
    pub fn request_exit(&mut self) {
        *self.exit = true;
    }
}

/// Opens a native OS window (`winit` + `softbuffer`) and drives `on_frame` on every tick/event.
///
/// `on_key` receives printable character shortcuts (such as `'1'`, `'2'`, `'3'`, `'d'`) before
/// standard navigation keys (`Tab`, arrows, `Enter`, `Space`, `Escape`) are queued into `OsPal`.
pub fn run_window<F, K>(
    config: OsWindowConfig,
    mut pal: OsPal,
    mut on_key: K,
    mut on_frame: F,
) -> Result<(), String>
where
    K: FnMut(&str, &mut OsPal, &mut bool),
    F: FnMut(&mut OsPal, &mut WindowContext<'_>),
{
    struct App<'a, F, K> {
        config: OsWindowConfig,
        pal: &'a mut OsPal,
        on_key: &'a mut K,
        on_frame: &'a mut F,
        window: Option<Rc<Window>>,
        surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
        cursor_pos: (f64, f64),
        win_size: (u32, u32),
        show_dirty_overlay: bool,
    }

    impl<F, K> App<'_, F, K>
    where
        K: FnMut(&str, &mut OsPal, &mut bool),
        F: FnMut(&mut OsPal, &mut WindowContext<'_>),
    {
        fn render_and_present(&mut self, event_loop: &ActiveEventLoop) {
            let (Some(window), Some(surface)) = (self.window.as_ref(), self.surface.as_mut()) else {
                return;
            };
            let size = window.inner_size();
            let w = size.width.max(1);
            let h = size.height.max(1);
            self.win_size = (w, h);

            let _ = surface.resize(NonZeroU32::new(w).unwrap(), NonZeroU32::new(h).unwrap());

            let mut should_exit = false;
            {
                let mut ctx = WindowContext {
                    window,
                    show_dirty_overlay: &mut self.show_dirty_overlay,
                    exit: &mut should_exit,
                };
                (self.on_frame)(self.pal, &mut ctx);
            }

            if let Ok(mut buffer) = surface.buffer_mut() {
                self.pal
                    .framebuffer()
                    .blit_to_window(&mut buffer, w, h, self.show_dirty_overlay);
                let _ = buffer.present();
            }

            if should_exit {
                event_loop.exit();
            }
        }
    }

    impl<F, K> ApplicationHandler for App<'_, F, K>
    where
        K: FnMut(&str, &mut OsPal, &mut bool),
        F: FnMut(&mut OsPal, &mut WindowContext<'_>),
    {
        fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
            if matches!(cause, StartCause::ResumeTimeReached { .. })
                && let Some(w) = self.window.as_ref()
            {
                w.request_redraw();
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + self.config.frame_interval,
            ));
        }

        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.window.is_some() {
                return;
            }
            let attrs = Window::default_attributes()
                .with_title(self.config.title.clone())
                .with_inner_size(LogicalSize::new(
                    self.config.window_width as f64,
                    self.config.window_height as f64,
                ));
            let win = match event_loop.create_window(attrs) {
                Ok(w) => Rc::new(w),
                Err(e) => {
                    eprintln!("failed to create OS window: {e}");
                    event_loop.exit();
                    return;
                }
            };
            let context = match softbuffer::Context::new(win.clone()) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("failed to create softbuffer context: {e}");
                    event_loop.exit();
                    return;
                }
            };
            let surface = match softbuffer::Surface::new(&context, win.clone()) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("failed to create softbuffer surface: {e}");
                    event_loop.exit();
                    return;
                }
            };
            let sz = win.inner_size();
            self.win_size = (sz.width.max(1), sz.height.max(1));
            self.pal.push_event(PalEvent::RedrawRequested);
            win.request_redraw();
            self.window = Some(win);
            self.surface = Some(surface);
        }

        fn window_event(
            &mut self,
            event_loop: &ActiveEventLoop,
            _window_id: WindowId,
            event: WindowEvent,
        ) {
            match event {
                WindowEvent::CloseRequested => {
                    self.pal.push_event(PalEvent::Quit);
                    event_loop.exit();
                }
                WindowEvent::Resized(sz) => {
                    self.win_size = (sz.width.max(1), sz.height.max(1));
                    self.pal.push_event(PalEvent::RedrawRequested);
                    if let Some(w) = self.window.as_ref() {
                        w.request_redraw();
                    }
                }
                WindowEvent::CursorMoved { position, .. } => {
                    self.cursor_pos = (position.x, position.y);
                    let (px, py) = self.pal.framebuffer().map_window_point(
                        position.x,
                        position.y,
                        self.win_size.0,
                        self.win_size.1,
                    );
                    self.pal.push_event(PalEvent::PointerMove { x: px, y: py });
                    if let Some(w) = self.window.as_ref() {
                        w.request_redraw();
                    }
                }
                WindowEvent::MouseInput {
                    state,
                    button: MouseButton::Left,
                    ..
                } => {
                    let (px, py) = self.pal.framebuffer().map_window_point(
                        self.cursor_pos.0,
                        self.cursor_pos.1,
                        self.win_size.0,
                        self.win_size.1,
                    );
                    let ev = match state {
                        ElementState::Pressed => PalEvent::PointerDown { x: px, y: py },
                        ElementState::Released => PalEvent::PointerUp { x: px, y: py },
                    };
                    self.pal.push_event(ev);
                    if let Some(w) = self.window.as_ref() {
                        w.request_redraw();
                    }
                }
                WindowEvent::KeyboardInput { event, .. }
                    if event.state == ElementState::Pressed =>
                {
                    match &event.logical_key {
                        Key::Named(NamedKey::Escape) => {
                            self.pal.push_event(PalEvent::Quit);
                            event_loop.exit();
                            return;
                        }
                        Key::Named(NamedKey::Tab | NamedKey::ArrowDown) => {
                            self.pal.push_event(PalEvent::FocusNext);
                        }
                        Key::Named(NamedKey::ArrowUp) => {
                            self.pal.push_event(PalEvent::FocusPrev);
                        }
                        Key::Named(NamedKey::ArrowLeft) => {
                            self.pal.push_event(PalEvent::Adjust(-4));
                        }
                        Key::Named(NamedKey::ArrowRight) => {
                            self.pal.push_event(PalEvent::Adjust(4));
                        }
                        Key::Named(NamedKey::Enter | NamedKey::Space) => {
                            self.pal.push_event(PalEvent::Confirm);
                        }
                        Key::Character(ch) => {
                            (self.on_key)(
                                ch.as_str(),
                                self.pal,
                                &mut self.show_dirty_overlay,
                            );
                        }
                        _ => {}
                    }
                    if let Some(w) = self.window.as_ref() {
                        w.request_redraw();
                    }
                }
                WindowEvent::RedrawRequested => {
                    self.render_and_present(event_loop);
                }
                _ => {}
            }
        }
    }

    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let show_dirty_overlay = config.show_dirty_overlay;
    let mut app = App {
        config,
        pal: &mut pal,
        on_key: &mut on_key,
        on_frame: &mut on_frame,
        window: None,
        surface: None,
        cursor_pos: (0.0, 0.0),
        win_size: (720, 520),
        show_dirty_overlay,
    };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())
}

// --- Zero-dependency standard 24-bit RGB PNG encoder (stored deflate blocks + Adler32 + CRC32) ---

fn write_png_xrgb(path: &Path, width: u32, height: u32, pixels: &[u32]) -> io::Result<()> {
    let mut f = File::create(path)?;
    f.write_all(&[137, 80, 78, 71, 13, 10, 26, 10])?;

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // 8-bit depth
    ihdr[9] = 2; // RGB truecolor
    write_png_chunk(&mut f, b"IHDR", &ihdr)?;

    let row_bytes = 1 + (width as usize) * 3;
    let mut raw = Vec::with_capacity(row_bytes * (height as usize));
    for y in 0..(height as usize) {
        raw.push(0); // Filter type 0 (None)
        let row_start = y * (width as usize);
        for x in 0..(width as usize) {
            let px = pixels[row_start + x];
            raw.push(((px >> 16) & 0xFF) as u8);
            raw.push(((px >> 8) & 0xFF) as u8);
            raw.push((px & 0xFF) as u8);
        }
    }

    // Zlib stream with stored (uncompressed) deflate blocks (max 65535 bytes each)
    let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 2) * 5 + 6);
    zlib.extend_from_slice(&[0x78, 0x01]);
    let chunks: Vec<&[u8]> = if raw.is_empty() {
        vec![&[]]
    } else {
        raw.chunks(65_535).collect()
    };
    for (idx, block) in chunks.iter().enumerate() {
        let is_last = idx + 1 == chunks.len();
        zlib.push(if is_last { 0x01 } else { 0x00 });
        let len = block.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    write_png_chunk(&mut f, b"IDAT", &zlib)?;
    write_png_chunk(&mut f, b"IEND", &[])?;
    Ok(())
}

fn write_png_chunk(f: &mut File, tag: &[u8; 4], data: &[u8]) -> io::Result<()> {
    f.write_all(&(data.len() as u32).to_be_bytes())?;
    f.write_all(tag)?;
    f.write_all(data)?;
    let mut crc = 0xFFFF_FFFFu32;
    for &b in tag.iter().chain(data.iter()) {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if (crc & 1) != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    f.write_all(&(!crc).to_be_bytes())
}

fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + byte as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

pub use hot_reload::{DeclarativeHotReload, HostRenderTier, HotReloadError, HotReloadFrame};

/// Host-side declarative UI hot-reload watcher, validator, and multi-tier frame renderer.
pub mod hot_reload {
    use std::fmt;
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::time::SystemTime;

    use crate::declarative::{RenderSummary, ScreenTier, SpecError, UiSpec};
    use crate::pixel::{Color, Rgb565, Xrgb8888};
    use crate::render::{FrameStats, render_mono_pages, render_strips};
    use crate::{DamageList, IRect};

    use super::OsFramebuffer;

    /// Target panel profile for host-side declarative hot-reload rendering.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum HostRenderTier {
        /// 128×64 1-bit monochrome OLED (`MonoPageSink`, 128-byte page buffer).
        Oled128x64Mono,
        /// 284×240 16-bit RGB565 SPI TFT (`DisplaySink<Rgb565>`, 4-line strip buffer).
        Tft284x240Rgb565,
        /// 480×320 32-bit XRGB8888 desktop/MPU (`DisplaySink<Xrgb8888>`, 4-line strip buffer).
        Desktop480x320Xrgb8888,
    }

    impl HostRenderTier {
        /// Physical pixel dimensions `(width, height)` for this tier.
        #[inline]
        pub const fn dimensions(self) -> (i32, i32) {
            match self {
                Self::Oled128x64Mono => (128, 64),
                Self::Tft284x240Rgb565 => (284, 240),
                Self::Desktop480x320Xrgb8888 => (480, 320),
            }
        }
    }

    /// Comparable frame result produced by a hot-reload render pass.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct HotReloadFrame {
        pub spec_hash: u64,
        pub frame_hash: u64,
        pub stats: FrameStats,
        pub summary: RenderSummary,
        pub width: i32,
        pub height: i32,
    }

    /// Error returned by [`DeclarativeHotReload`].
    #[derive(Debug)]
    pub enum HotReloadError {
        Io(io::Error),
        Spec(SpecError),
        NoActiveSpec,
    }

    impl fmt::Display for HotReloadError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                Self::Io(e) => write!(f, "hot-reload I/O error: {e}"),
                Self::Spec(e) => write!(f, "declarative spec error: {e:?}"),
                Self::NoActiveSpec => write!(f, "no active validated UiSpec loaded"),
            }
        }
    }

    impl std::error::Error for HotReloadError {}

    impl From<io::Error> for HotReloadError {
        fn from(e: io::Error) -> Self {
            Self::Io(e)
        }
    }

    impl From<SpecError> for HotReloadError {
        fn from(e: SpecError) -> Self {
            Self::Spec(e)
        }
    }

    /// Watches a declarative UI DSL file, validates edits, and preserves the last-known-good
    /// [`UiSpec`] on parse/validation errors.
    pub struct DeclarativeHotReload {
        path: PathBuf,
        last_mtime: Option<SystemTime>,
        last_raw_hash: Option<u64>,
        active_spec: Option<UiSpec>,
    }

    impl DeclarativeHotReload {
        /// Creates a hot-reload watcher for `path`.
        pub fn new(path: impl Into<PathBuf>) -> Self {
            Self {
                path: path.into(),
                last_mtime: None,
                last_raw_hash: None,
                active_spec: None,
            }
        }

        /// Watched file path.
        #[inline]
        pub fn path(&self) -> &Path {
            &self.path
        }

        /// Currently active validated [`UiSpec`], if any.
        #[inline]
        pub fn spec(&self) -> Option<&UiSpec> {
            self.active_spec.as_ref()
        }

        /// Hash of the last loaded raw DSL source.
        #[inline]
        pub fn spec_hash(&self) -> Option<u64> {
            self.last_raw_hash
        }

        /// Polls the watched file for changes, parsing and validating any new content.
        ///
        /// Returns `Ok(true)` if a new valid spec was loaded, `Ok(false)` if unchanged.
        /// On parse or validation errors, the previous valid `active_spec` is preserved.
        pub fn poll_reload(&mut self) -> Result<bool, HotReloadError> {
            let meta = fs::metadata(&self.path)?;
            let mtime = meta.modified().ok();
            let text = fs::read_to_string(&self.path)?;
            let raw_hash = fnv1a64(text.as_bytes());

            if self.last_mtime == mtime && self.last_raw_hash == Some(raw_hash) {
                return Ok(false);
            }

            self.last_mtime = mtime;
            let parsed = UiSpec::parse_dsl(&text)?;
            self.last_raw_hash = Some(raw_hash);
            self.active_spec = Some(parsed);
            Ok(true)
        }

        /// Renders the active [`UiSpec`] into `fb` for `tier` and returns a comparable [`HotReloadFrame`].
        pub fn render_frame(
            &self,
            fb: &mut OsFramebuffer,
            tier: HostRenderTier,
        ) -> Result<HotReloadFrame, HotReloadError> {
            let spec = self.active_spec.as_ref().ok_or(HotReloadError::NoActiveSpec)?;
            let (w, h) = tier.dimensions();
            fb.resize_panel(w, h);
            fb.clear_dirty_overlay();

            let screen = IRect::new(0, 0, w, h);
            let mut damage = DamageList::<8>::with_bounds(screen);
            damage.push(screen);

            let mut summary = RenderSummary::default();
            let stats = match tier {
                HostRenderTier::Oled128x64Mono => {
                    let mut page_buf = [0u8; 128];
                    render_mono_pages(&damage, 64, Color::BLACK, &mut page_buf, fb, |c| {
                        summary = spec.render(c, screen).unwrap_or_default();
                    })
                    .map_err(|_| io::Error::other("mono render failed"))?
                }
                HostRenderTier::Tft284x240Rgb565 => {
                    let theme = spec.theme.resolve(
                        ScreenTier::from_rect(screen),
                        spec.accent_override,
                        spec.bar_fg_override,
                    );
                    let mut strip_buf = [Rgb565::BLACK; 284 * 4];
                    render_strips(&damage, theme.bg, &mut strip_buf, fb, |c| {
                        summary = spec.render(c, screen).unwrap_or_default();
                    })
                    .map_err(|_| io::Error::other("rgb565 render failed"))?
                }
                HostRenderTier::Desktop480x320Xrgb8888 => {
                    let theme = spec.theme.resolve(
                        ScreenTier::from_rect(screen),
                        spec.accent_override,
                        spec.bar_fg_override,
                    );
                    let mut strip_buf = [Xrgb8888::BLACK; 480 * 4];
                    render_strips(&damage, theme.bg, &mut strip_buf, fb, |c| {
                        summary = spec.render(c, screen).unwrap_or_default();
                    })
                    .map_err(|_| io::Error::other("xrgb8888 render failed"))?
                }
            };

            let frame_hash = hash_u32_slice(fb.pixels());
            Ok(HotReloadFrame {
                spec_hash: self.last_raw_hash.unwrap_or(0),
                frame_hash,
                stats,
                summary,
                width: w,
                height: h,
            })
        }
    }

    fn fnv1a64(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    }

    fn hash_u32_slice(pixels: &[u32]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &px in pixels {
            for b in px.to_le_bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
        }
        h
    }
}
