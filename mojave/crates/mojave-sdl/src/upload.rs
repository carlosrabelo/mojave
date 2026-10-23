//! Which pixels a frame uploads.

use mojave_core::{DirtyRect, Framebuffer};

/// Window client size for a framebuffer drawn at `scale`.
pub(crate) fn client_size(width: u16, height: u16, scale: u32) -> Option<(u32, u32)> {
    Some((
        u32::from(width).checked_mul(scale)?,
        u32::from(height).checked_mul(scale)?,
    ))
}

/// Rectangle to upload this frame. The first frame is the whole buffer.
///
/// Clears the dirty flag after choosing the rectangle.
pub(crate) fn take_upload(screen: &mut Framebuffer, first: bool) -> Option<DirtyRect> {
    let rect = if first {
        Some(DirtyRect {
            x: 0,
            y: 0,
            width: screen.width(),
            height: screen.height(),
        })
    } else {
        screen.dirty()
    };
    screen.clear_dirty();
    rect.filter(|rect| rect.width > 0 && rect.height > 0)
}

#[cfg(test)]
mod tests {
    use mojave_core::{DirtyRect, Framebuffer};

    use super::{client_size, take_upload};

    #[test]
    fn scale_multiplies_the_client_size() {
        assert_eq!(client_size(256, 192, 1), Some((256, 192)));
        assert_eq!(client_size(256, 192, 2), Some((512, 384)));
        assert_eq!(client_size(256, 192, u32::MAX), None);
    }

    #[test]
    fn the_first_frame_uploads_the_whole_buffer_and_later_frames_upload_the_dirty_rect() {
        let mut screen = Framebuffer::new(8, 4);
        let first = take_upload(&mut screen, true).unwrap();
        assert_eq!(
            first,
            DirtyRect {
                x: 0,
                y: 0,
                width: 8,
                height: 4,
            }
        );
        assert!(screen.dirty().is_none());

        screen.set_pixel(2, 1, 0xFF00_00AA);
        let next = take_upload(&mut screen, false).unwrap();
        assert_eq!(
            next,
            DirtyRect {
                x: 2,
                y: 1,
                width: 1,
                height: 1,
            }
        );
        assert!(screen.dirty().is_none());
        assert!(take_upload(&mut screen, false).is_none());
    }
}
