use crate::config::AspectRatio;
use crate::gui::font::draw_text_on_buf;
use image::{ImageBuffer, Rgb};
use std::path::Path;

#[derive(Debug, Clone, Copy)]
pub struct Viewport {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

pub fn compute_viewport(
    win_w: usize,
    win_h: usize,
    src_w: usize,
    src_h: usize,
    aspect: AspectRatio,
    gui_active: bool,
) -> Viewport {
    if win_w == 0 || win_h == 0 || src_w == 0 || src_h == 0 {
        return Viewport { x: 0, y: 0, w: 0, h: 0 };
    }
    let target_aspect = if gui_active {
        (src_w as f64) / (src_h as f64)
    } else {
        match aspect {
            AspectRatio::FourThree => 4.0 / 3.0,
            AspectRatio::EightSeven => 8.0 / 7.0,
            AspectRatio::SixteenNine => 16.0 / 9.0,
            AspectRatio::Stretch => return Viewport { x: 0, y: 0, w: win_w, h: win_h },
        }
    };

    let win_aspect = (win_w as f64) / (win_h as f64);
    let (w, h) = if win_aspect > target_aspect {
        let h = win_h;
        let w = ((h as f64 * target_aspect).round() as usize).min(win_w);
        (w, h)
    } else {
        let w = win_w;
        let h = ((w as f64 / target_aspect).round() as usize).min(win_h);
        (w, h)
    };
    Viewport {
        x: (win_w - w) / 2,
        y: (win_h - h) / 2,
        w,
        h,
    }
}

/// Resample any game framebuffer into `dst_w x dst_h` for the translucent GUI backdrop.
pub fn resample_to(
    src: &[u32],
    src_w: usize,
    src_h: usize,
    dst: &mut [u32],
    dst_w: usize,
    dst_h: usize,
) {
    if src_w == 0
        || src_h == 0
        || dst_w == 0
        || dst_h == 0
        || src.len() < src_w * src_h
        || dst.len() != dst_w * dst_h
    {
        return;
    }
    let x_map: Vec<usize> = (0..dst_w).map(|x| (x * src_w) / dst_w).collect();
    for y in 0..dst_h {
        let sy = (y * src_h) / dst_h;
        let src_row = &src[sy * src_w..(sy + 1) * src_w];
        let dst_row = &mut dst[y * dst_w..(y + 1) * dst_w];
        for (out, &sx) in dst_row.iter_mut().zip(x_map.iter()) {
            *out = src_row[sx];
        }
    }
}

/// Draw classic bottom-left OSD message and optional FPS counter onto a source framebuffer.
pub fn draw_osd(buf: &mut [u32], w: usize, h: usize, message: Option<&str>, fps: Option<f32>) {
    if let Some(msg) = message {
        draw_text_on_buf(buf, w, h, 4, h as i32 - 10, msg, 0x00FF_FFFF, true);
    }
    if let Some(fps_val) = fps {
        let txt = format!("{:02.0} FPS", fps_val);
        let tx = (w as i32 - (txt.len() as i32) * 6 - 4).max(4);
        draw_text_on_buf(buf, w, h, tx, 4, &txt, 0x00FF_E868, true);
    }
}

/// Save a 32-bit `0x00RRGGBB` framebuffer as a compressed PNG screenshot via `image`.
pub fn save_screenshot_png(path: &Path, buf: &[u32], w: usize, h: usize) -> Result<(), String> {
    if w == 0 || h == 0 || buf.len() < w * h {
        return Err("EMPTY FRAMEBUFFER".into());
    }
    let mut img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::new(w as u32, h as u32);
    for (y, row) in buf[..w * h].chunks_exact(w).enumerate() {
        for (x, &p) in row.iter().enumerate() {
            img.put_pixel(
                x as u32,
                y as u32,
                Rgb([
                    ((p >> 16) & 0xFF) as u8,
                    ((p >> 8) & 0xFF) as u8,
                    (p & 0xFF) as u8,
                ]),
            );
        }
    }
    img.save(path).map_err(|e| e.to_string())
}
