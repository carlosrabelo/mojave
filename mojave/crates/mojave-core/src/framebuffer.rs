//! Pixel buffer a video device draws into.
//!
//! Pixels are packed `0xAABBGGRR`. Guest bus reads return 0 and guest writes
//! change nothing. Drawing goes through `set_pixel`.

use crate::Device;

/// Default screen width, in pixels.
pub const DEFAULT_WIDTH: u16 = 256;
/// Default screen height, in pixels.
pub const DEFAULT_HEIGHT: u16 = 192;

const BLACK: u32 = 0xFF00_0000;

/// Half-open dirty rectangle, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirtyRect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

/// One framebuffer. `width` and `height` are fixed after construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Framebuffer {
    width: u16,
    height: u16,
    pixels: Vec<u32>,
    dirty: Option<DirtyRect>,
}

impl Framebuffer {
    /// Black screen of `width` by `height`, with a clear dirty flag.
    pub fn new(width: u16, height: u16) -> Self {
        let mut screen = Self {
            width,
            height,
            pixels: vec![BLACK; usize::from(width) * usize::from(height)],
            dirty: None,
        };
        screen.reset_pixels();
        screen
    }

    /// Width in pixels.
    pub fn width(&self) -> u16 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u16 {
        self.height
    }

    /// The dirty rectangle, when any pixel has changed since `clear_dirty`.
    pub fn dirty(&self) -> Option<DirtyRect> {
        self.dirty
    }

    /// Pixel at `(x, y)`. Coordinates outside the frame return 0.
    pub fn get_pixel(&self, x: u16, y: u16) -> u32 {
        self.index(x, y)
            .map(|index| self.pixels[index])
            .unwrap_or(0)
    }

    /// Store `color` at `(x, y)` and mark that pixel dirty.
    ///
    /// Coordinates outside the frame change nothing.
    pub fn set_pixel(&mut self, x: u16, y: u16, color: u32) {
        let Some(index) = self.index(x, y) else {
            return;
        };
        self.pixels[index] = color;
        self.mark_dirty(DirtyRect {
            x,
            y,
            width: 1,
            height: 1,
        });
    }

    /// Set every pixel to `color` and mark the whole frame dirty.
    pub fn fill(&mut self, color: u32) {
        self.pixels.fill(color);
        self.mark_whole_frame();
    }

    /// Write a color that depends only on `x` and `y`, and mark the whole frame dirty.
    ///
    /// The low byte is `x`, the next byte is `y`, the next is `x ^ y`, and the high byte is `0xFF`.
    pub fn fill_snow(&mut self) {
        for y in 0..self.height {
            for x in 0..self.width {
                let index = usize::from(y) * usize::from(self.width) + usize::from(x);
                self.pixels[index] = snow_color(x, y);
            }
        }
        self.mark_whole_frame();
    }

    /// Expand the dirty rectangle to include `rect`. An empty rect changes nothing.
    pub fn mark_dirty(&mut self, rect: DirtyRect) {
        if rect.width == 0 || rect.height == 0 {
            return;
        }
        self.dirty = Some(match self.dirty {
            Some(current) => union(current, rect),
            None => rect,
        });
    }

    /// Clear the dirty flag and the rectangle.
    pub fn clear_dirty(&mut self) {
        self.dirty = None;
    }

    fn index(&self, x: u16, y: u16) -> Option<usize> {
        if x >= self.width || y >= self.height {
            return None;
        }
        Some(usize::from(y) * usize::from(self.width) + usize::from(x))
    }

    fn mark_whole_frame(&mut self) {
        self.mark_dirty(DirtyRect {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        });
    }

    fn reset_pixels(&mut self) {
        self.pixels.fill(BLACK);
        self.dirty = None;
    }
}

impl Default for Framebuffer {
    fn default() -> Self {
        Self::new(DEFAULT_WIDTH, DEFAULT_HEIGHT)
    }
}

impl Device for Framebuffer {
    fn read(&mut self, _address: u16) -> u8 {
        0
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn reset(&mut self) {
        self.reset_pixels();
    }

    fn is_read_only(&self) -> bool {
        true
    }
}

fn snow_color(x: u16, y: u16) -> u32 {
    let x = u32::from(x);
    let y = u32::from(y);
    let red = x & 0xFF;
    let green = y & 0xFF;
    let blue = (x ^ y) & 0xFF;
    0xFF00_0000 | (blue << 16) | (green << 8) | red
}

fn union(left: DirtyRect, right: DirtyRect) -> DirtyRect {
    let x0 = u32::from(left.x).min(u32::from(right.x));
    let y0 = u32::from(left.y).min(u32::from(right.y));
    let x1 = (u32::from(left.x) + u32::from(left.width))
        .max(u32::from(right.x) + u32::from(right.width));
    let y1 = (u32::from(left.y) + u32::from(left.height))
        .max(u32::from(right.y) + u32::from(right.height));
    DirtyRect {
        x: u16::try_from(x0).unwrap_or(u16::MAX),
        y: u16::try_from(y0).unwrap_or(u16::MAX),
        width: u16::try_from(x1 - x0).unwrap_or(u16::MAX),
        height: u16::try_from(y1 - y0).unwrap_or(u16::MAX),
    }
}

#[cfg(test)]
mod tests {
    use super::{BLACK, DirtyRect, Framebuffer};
    use crate::Device;

    #[test]
    fn snow_is_stable_and_pixels_follow_x_and_y() {
        let mut first = Framebuffer::new(4, 3);
        let mut second = Framebuffer::new(4, 3);
        first.fill_snow();
        second.fill_snow();
        assert_eq!(first, second);
        assert_eq!(first.get_pixel(0, 0), 0xFF00_0000);
        assert_eq!(first.get_pixel(1, 0), 0xFF01_0001);
        assert_eq!(first.get_pixel(0, 1), 0xFF01_0100);
        assert_eq!(first.get_pixel(2, 2), 0xFF00_0202);
        assert_eq!(
            first.dirty(),
            Some(DirtyRect {
                x: 0,
                y: 0,
                width: 4,
                height: 3,
            })
        );
    }

    #[test]
    fn dirty_grows_to_the_union_and_clears() {
        let mut screen = Framebuffer::new(32, 24);
        screen.mark_dirty(DirtyRect {
            x: 1,
            y: 2,
            width: 3,
            height: 4,
        });
        screen.mark_dirty(DirtyRect {
            x: 10,
            y: 0,
            width: 2,
            height: 2,
        });
        screen.mark_dirty(DirtyRect {
            x: 4,
            y: 4,
            width: 0,
            height: 5,
        });
        assert_eq!(
            screen.dirty(),
            Some(DirtyRect {
                x: 1,
                y: 0,
                width: 11,
                height: 6,
            })
        );
        screen.clear_dirty();
        assert_eq!(screen.dirty(), None);
    }

    #[test]
    fn set_pixel_marks_that_pixel_and_reset_fills_black() {
        let mut screen = Framebuffer::default();
        assert_eq!(screen.width(), 256);
        assert_eq!(screen.height(), 192);
        screen.set_pixel(5, 6, 0xFF00_11AA);
        screen.set_pixel(300, 1, 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(5, 6), 0xFF00_11AA);
        assert_eq!(screen.get_pixel(300, 1), 0);
        assert_eq!(
            screen.dirty(),
            Some(DirtyRect {
                x: 5,
                y: 6,
                width: 1,
                height: 1,
            })
        );
        screen.fill(0xFF11_2233);
        assert_eq!(screen.get_pixel(0, 0), 0xFF11_2233);
        assert_eq!(
            screen.dirty(),
            Some(DirtyRect {
                x: 0,
                y: 0,
                width: 256,
                height: 192,
            })
        );
        Device::reset(&mut screen);
        assert_eq!(screen.get_pixel(0, 0), BLACK);
        assert_eq!(screen.get_pixel(5, 6), BLACK);
        assert_eq!(screen.dirty(), None);
        assert_eq!(screen.read(0), 0);
        screen.write(0, 0xFF);
        assert_eq!(screen.get_pixel(0, 0), BLACK);
        assert!(screen.is_read_only());
    }
}
