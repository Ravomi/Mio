//! Zero-dependency Linux MPU framebuffer (`/dev/fb0`) and `evdev` input backend.
//!
//! Works without X11 or Wayland and compiles statically to `aarch64-unknown-linux-musl`
//! as well as `x86_64-unknown-linux-gnu`.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;

use crate::IRect;
use crate::pal::PalEvent;
use crate::pixel::{Rgb565, Xrgb8888};
use crate::render::DisplaySink;

/// Framebuffer geometry parsed from `/sys/class/graphics/fbN/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FbInfo {
    pub width: i32,
    pub height: i32,
    pub bits_per_pixel: u32,
    pub stride_bytes: usize,
}

impl FbInfo {
    /// Reads framebuffer metadata from `/sys/class/graphics/<fb_name>/` (e.g. `"fb0"`).
    pub fn from_sysfs(fb_name: &str) -> io::Result<Self> {
        let base = format!("/sys/class/graphics/{fb_name}");
        let vsize = fs::read_to_string(format!("{base}/virtual_size"))?;
        let mut parts = vsize.trim().split(',');
        let width: i32 = parts
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid virtual_size"))?;
        let height: i32 = parts
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid virtual_size"))?;

        let bpp_str = fs::read_to_string(format!("{base}/bits_per_pixel"))?;
        let bits_per_pixel: u32 = bpp_str
            .trim()
            .parse()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid bits_per_pixel"))?;

        let stride_bytes = fs::read_to_string(format!("{base}/stride"))
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or_else(|| (width.max(0) as usize) * ((bits_per_pixel as usize) / 8));

        Ok(Self {
            width,
            height,
            bits_per_pixel,
            stride_bytes,
        })
    }

    /// Physical screen bounds as an [`IRect`].
    #[inline]
    pub const fn bounds(self) -> IRect {
        IRect::new(0, 0, self.width, self.height)
    }
}

/// Linux `/dev/fbN` dirty-rect sink (supports `Rgb565` and `Xrgb8888`, zero `unsafe`).
pub struct LinuxFbSink {
    file: File,
    info: FbInfo,
    row_scratch: Vec<u8>,
}

impl LinuxFbSink {
    /// Opens `/dev/fb0` (or another framebuffer device) using sysfs metadata.
    pub fn open(fb_name: &str) -> io::Result<Self> {
        let info = FbInfo::from_sysfs(fb_name)?;
        let dev_path = format!("/dev/{fb_name}");
        Self::open_with_info(dev_path, info)
    }

    /// Opens an arbitrary file/device path with explicit [`FbInfo`] (useful for testing).
    pub fn open_with_info(path: impl AsRef<Path>, info: FbInfo) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        Ok(Self {
            file,
            info,
            row_scratch: Vec::with_capacity(info.stride_bytes),
        })
    }

    /// Framebuffer geometry and pixel format metadata.
    #[inline]
    pub const fn info(&self) -> FbInfo {
        self.info
    }

    fn write_rows(
        &mut self,
        rect: IRect,
        src_width: usize,
        bytes_per_pixel: usize,
        mut encode_row: impl FnMut(usize, usize, &mut Vec<u8>),
    ) -> io::Result<()> {
        let clipped = rect.intersect(self.info.bounds());
        if clipped.is_empty() {
            return Ok(());
        }
        let x_skip = (clipped.x0 - rect.x0) as usize;
        let row_pixels = clipped.width() as usize;

        for y in clipped.y0..clipped.y1 {
            let src_row = (y - rect.y0) as usize;
            let src_start = src_row * src_width + x_skip;
            self.row_scratch.clear();
            encode_row(src_start, row_pixels, &mut self.row_scratch);

            let offset =
                (y as u64) * (self.info.stride_bytes as u64) + (clipped.x0 as u64) * (bytes_per_pixel as u64);
            self.file.seek(SeekFrom::Start(offset))?;
            self.file.write_all(&self.row_scratch)?;
        }
        Ok(())
    }
}

impl DisplaySink<Rgb565> for LinuxFbSink {
    type Error = io::Error;

    fn flush(&mut self, rect: IRect, pixels: &[Rgb565]) -> Result<(), Self::Error> {
        if self.info.bits_per_pixel != 16 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "framebuffer is not 16-bit RGB565",
            ));
        }
        let src_width = rect.width() as usize;
        self.write_rows(rect, src_width, 2, |start, count, out| {
            for px in &pixels[start..start + count] {
                out.extend_from_slice(&px.to_le_bytes());
            }
        })
    }
}

impl DisplaySink<Xrgb8888> for LinuxFbSink {
    type Error = io::Error;

    fn flush(&mut self, rect: IRect, pixels: &[Xrgb8888]) -> Result<(), Self::Error> {
        if self.info.bits_per_pixel != 32 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "framebuffer is not 32-bit XRGB8888",
            ));
        }
        let src_width = rect.width() as usize;
        self.write_rows(rect, src_width, 4, |start, count, out| {
            for px in &pixels[start..start + count] {
                out.extend_from_slice(&px.0.to_le_bytes());
            }
        })
    }
}

/// Decoded Linux `evdev` input event (raw `type`, `code`, `value`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawInputEvent {
    pub event_type: u16,
    pub code: u16,
    pub value: i32,
}

impl RawInputEvent {
    /// Decodes a Linux `struct input_event` from 24-byte (64-bit) or 16-byte (32-bit) bytes.
    pub fn from_le_bytes(bytes: &[u8]) -> Option<Self> {
        let offset = match bytes.len() {
            24 => 16, // 64-bit timeval (tv_sec: i64, tv_usec: i64)
            16 => 8,  // 32-bit timeval (tv_sec: i32, tv_usec: i32)
            _ => return None,
        };
        let event_type = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
        let code = u16::from_le_bytes([bytes[offset + 2], bytes[offset + 3]]);
        let value = i32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]);
        Some(Self {
            event_type,
            code,
            value,
        })
    }
}

/// Stateful converter mapping raw Linux `evdev` (`EV_KEY`, `EV_ABS`, `EV_SYN`) packets into [`PalEvent`]s.
#[derive(Debug, Clone, Copy, Default)]
pub struct EvdevMapper {
    abs_x: i32,
    abs_y: i32,
    pending_move: bool,
}

impl EvdevMapper {
    pub const EV_SYN: u16 = 0x00;
    pub const EV_KEY: u16 = 0x01;
    pub const EV_ABS: u16 = 0x03;

    pub const ABS_X: u16 = 0x00;
    pub const ABS_Y: u16 = 0x01;
    pub const ABS_MT_POSITION_X: u16 = 0x35;
    pub const ABS_MT_POSITION_Y: u16 = 0x36;

    pub const KEY_ESC: u16 = 1;
    pub const KEY_TAB: u16 = 15;
    pub const KEY_ENTER: u16 = 28;
    pub const KEY_SPACE: u16 = 57;
    pub const KEY_UP: u16 = 103;
    pub const KEY_LEFT: u16 = 105;
    pub const KEY_RIGHT: u16 = 106;
    pub const KEY_DOWN: u16 = 108;
    pub const BTN_LEFT: u16 = 0x110;
    pub const BTN_TOUCH: u16 = 0x14a;

    /// Creates a new `evdev` event mapper.
    pub const fn new() -> Self {
        Self {
            abs_x: 0,
            abs_y: 0,
            pending_move: false,
        }
    }

    /// Feeds one [`RawInputEvent`] and optionally emits a high-level [`PalEvent`].
    pub fn map_event(&mut self, ev: RawInputEvent) -> Option<PalEvent> {
        match ev.event_type {
            Self::EV_ABS => match ev.code {
                Self::ABS_X | Self::ABS_MT_POSITION_X => {
                    self.abs_x = ev.value;
                    self.pending_move = true;
                    None
                }
                Self::ABS_Y | Self::ABS_MT_POSITION_Y => {
                    self.abs_y = ev.value;
                    self.pending_move = true;
                    None
                }
                _ => None,
            },
            Self::EV_SYN if self.pending_move => {
                self.pending_move = false;
                Some(PalEvent::PointerMove {
                    x: self.abs_x,
                    y: self.abs_y,
                })
            }
            Self::EV_KEY => match (ev.code, ev.value) {
                (Self::BTN_TOUCH | Self::BTN_LEFT, 1) => Some(PalEvent::PointerDown {
                    x: self.abs_x,
                    y: self.abs_y,
                }),
                (Self::BTN_TOUCH | Self::BTN_LEFT, 0) => Some(PalEvent::PointerUp {
                    x: self.abs_x,
                    y: self.abs_y,
                }),
                // Press (`1`) or typematic repeat (`2`) for navigation keys:
                (Self::KEY_DOWN | Self::KEY_TAB, 1 | 2) => Some(PalEvent::FocusNext),
                (Self::KEY_UP, 1 | 2) => Some(PalEvent::FocusPrev),
                (Self::KEY_LEFT, 1 | 2) => Some(PalEvent::Adjust(-1)),
                (Self::KEY_RIGHT, 1 | 2) => Some(PalEvent::Adjust(1)),
                (Self::KEY_ENTER | Self::KEY_SPACE, 1) => Some(PalEvent::Confirm),
                (Self::KEY_ESC, 1) => Some(PalEvent::Quit),
                _ => None,
            },
            _ => None,
        }
    }
}
