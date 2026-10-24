//! One SDL window on screen `main`.

use mojave_core::{Cpu, DirtyRect, Framebuffer, Machine, SharedFramebuffer};
use mojave_session::{
    Clock, DEFAULT_FRAME_HZ, install_host_signals, step_for_frame, take_host_break, take_host_quit,
};
use sdl2::pixels::PixelFormatEnum;
use sdl2::rect::Rect;
use sdl2::render::{Canvas, Texture};
use sdl2::video::Window;

use crate::keys::take_event;
use crate::upload::{client_size, take_upload};

/// Stop after this many presented frames, or when the window closes.
#[derive(Clone, Copy)]
pub(crate) enum Limit {
    #[cfg_attr(not(test), allow(dead_code))]
    Frames(u32),
    UntilClose,
}

/// What the first presented frame showed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Shown {
    pub client_width: u32,
    pub client_height: u32,
    pub first_pixel: u32,
    pub pixel_1_0: u32,
    /// Client pixel at column 3, row 1. At scale 1 this is the framebuffer pixel.
    pub pixel_3_1: u32,
}

pub(crate) fn show(
    screen: SharedFramebuffer,
    mut machine: Option<&mut Machine<Box<dyn Cpu>>>,
    scale: u32,
    limit: Limit,
    video_driver: Option<&str>,
) -> Result<Shown, String> {
    let (width, height) = {
        let frame = screen.borrow();
        (frame.width(), frame.height())
    };
    let (client_width, client_height) =
        client_size(width, height, scale).ok_or_else(|| "scale is too large".to_string())?;
    if let Some(driver) = video_driver {
        sdl2::hint::set("SDL_VIDEO_DRIVER", driver);
    }
    sdl2::hint::set("SDL_RENDER_SCALE_QUALITY", "0");
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let window = video
        .window("mojave", client_width, client_height)
        .position_centered()
        .build()
        .map_err(|err| err.to_string())?;
    let mut canvas = window
        .into_canvas()
        .software()
        .build()
        .map_err(|err| err.to_string())?;
    let creator = canvas.texture_creator();
    let mut texture = creator
        .create_texture_streaming(
            PixelFormatEnum::ABGR8888,
            u32::from(width),
            u32::from(height),
        )
        .map_err(|err| err.to_string())?;
    let mut pump = sdl.event_pump()?;
    install_host_signals();
    let mut clock = Clock::new(
        machine
            .as_ref()
            .map(|guest| guest.guest_cpu_clock_hz())
            .unwrap_or(0),
    );
    clock.reset();
    let mut first = true;
    let mut presented = 0u32;
    let mut shown = None;
    loop {
        if let Limit::Frames(max) = limit
            && presented >= max
        {
            break;
        }
        if take_host_quit() {
            return shown.ok_or_else(|| "window closed before a frame".to_string());
        }
        for event in pump.poll_iter() {
            if take_event(machine.as_deref_mut(), &event) {
                return shown.ok_or_else(|| "window closed before a frame".to_string());
            }
        }
        if let Some(guest) = machine.as_deref_mut() {
            if take_host_break()
                && let Some(tty) = guest.tty()
            {
                tty.raise_break();
            }
            step_for_frame(guest, &mut clock, DEFAULT_FRAME_HZ, || false);
        }
        {
            let mut frame = screen.borrow_mut();
            if let Some(rect) = take_upload(&mut frame, first) {
                upload(&mut texture, &frame, rect)?;
            }
        }
        canvas
            .copy(&texture, None, None)
            .map_err(|err| err.to_string())?;
        if first {
            let (client_width, client_height) = canvas.window().size();
            shown = Some(Shown {
                client_width,
                client_height,
                first_pixel: read_pixel(&canvas, 0, 0)?,
                pixel_1_0: read_pixel(&canvas, 1, 0)?,
                pixel_3_1: read_pixel(&canvas, 3, 1)?,
            });
            first = false;
        }
        canvas.present();
        presented += 1;
    }
    shown.ok_or_else(|| "no frame was presented".to_string())
}

fn upload(texture: &mut Texture, screen: &Framebuffer, rect: DirtyRect) -> Result<(), String> {
    texture
        .with_lock(Some(sdl_rect(rect)), |bytes, pitch| {
            for row in 0..rect.height {
                for col in 0..rect.width {
                    let color = screen.get_pixel(rect.x + col, rect.y + row);
                    let at = usize::from(row) * pitch + usize::from(col) * 4;
                    bytes[at..at + 4].copy_from_slice(&rgba_bytes(color));
                }
            }
        })
        .map_err(|err| err.to_string())
}

fn read_pixel(canvas: &Canvas<Window>, x: i32, y: i32) -> Result<u32, String> {
    let bytes = canvas.read_pixels(Some(Rect::new(x, y, 1, 1)), PixelFormatEnum::ABGR8888)?;
    if bytes.len() < 4 {
        return Err("short pixel read".to_string());
    }
    Ok(u32::from(bytes[0])
        | (u32::from(bytes[1]) << 8)
        | (u32::from(bytes[2]) << 16)
        | (u32::from(bytes[3]) << 24))
}

fn sdl_rect(rect: DirtyRect) -> Rect {
    Rect::new(
        i32::from(rect.x),
        i32::from(rect.y),
        u32::from(rect.width),
        u32::from(rect.height),
    )
}

fn rgba_bytes(color: u32) -> [u8; 4] {
    [
        u8::try_from(color & 0xFF).unwrap_or(0),
        u8::try_from((color >> 8) & 0xFF).unwrap_or(0),
        u8::try_from((color >> 16) & 0xFF).unwrap_or(0),
        u8::try_from((color >> 24) & 0xFF).unwrap_or(0),
    ]
}
