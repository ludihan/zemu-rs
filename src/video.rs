use crate::config::{AspectRatio, VideoFilter};
use crate::gui::font::draw_text_on_buf;
use std::fs::File;
use std::io::Write;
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

/// Blit a 32-bit `0x00RRGGBB` source framebuffer into the `softbuffer` window buffer with filter & aspect ratio.
#[allow(clippy::too_many_arguments)]
pub fn present_frame(
    dst: &mut [u32],
    dst_w: usize,
    dst_h: usize,
    src: &[u32],
    src_w: usize,
    src_h: usize,
    vp: Viewport,
    filter: VideoFilter,
    apply_filter: bool,
) {
    if vp.w == 0 || vp.h == 0 || src_w == 0 || src_h == 0 || src.len() < src_w * src_h {
        dst.fill(0x0000_0000);
        return;
    }

    // Only clear letterbox/pillarbox bars when viewport doesn't fill the full window
    if vp.x > 0 || vp.y > 0 || vp.w < dst_w || vp.h < dst_h {
        // Top & bottom bars
        if vp.y > 0 {
            dst[..vp.y * dst_w].fill(0);
        }
        let bot_start = (vp.y + vp.h).min(dst_h) * dst_w;
        if bot_start < dst.len() {
            dst[bot_start..].fill(0);
        }
        // Left & right bars
        if vp.x > 0 || vp.x + vp.w < dst_w {
            for dy in 0..vp.h {
                let row = (vp.y + dy) * dst_w;
                if vp.x > 0 {
                    dst[row..row + vp.x].fill(0);
                }
                let rx = vp.x + vp.w;
                if rx < dst_w {
                    dst[row + rx..row + dst_w].fill(0);
                }
            }
        }
    }

    let eff_filter = if apply_filter { filter } else { VideoFilter::None };

    // Fast path for unfiltered nearest-neighbor (used by GUI and default game mode):
    // precompute X map once, render each unique source row once, memcpy duplicate vertical rows.
    if eff_filter == VideoFilter::None {
        let mut x_map = Vec::with_capacity(vp.w);
        for dx in 0..vp.w {
            x_map.push((dx * src_w) / vp.w);
        }

        let mut prev_sy = usize::MAX;
        let mut prev_out_row = 0usize;

        for dy in 0..vp.h {
            let sy = (dy * src_h) / vp.h;
            let out_row = (vp.y + dy) * dst_w + vp.x;
            if sy == prev_sy {
                dst.copy_within(prev_out_row..prev_out_row + vp.w, out_row);
            } else {
                let src_row = &src[sy * src_w..(sy + 1) * src_w];
                let dst_slice = &mut dst[out_row..out_row + vp.w];
                for (out_px, &sx) in dst_slice.iter_mut().zip(x_map.iter()) {
                    *out_px = src_row[sx];
                }
                prev_sy = sy;
                prev_out_row = out_row;
            }
        }
        return;
    }

    // Filtered path with precomputed X map
    let mut x_map = Vec::with_capacity(vp.w);
    if eff_filter != VideoFilter::Interpolation {
        for dx in 0..vp.w {
            x_map.push((dx * src_w) / vp.w);
        }
    }

    for dy in 0..vp.h {
        let out_row = (vp.y + dy) * dst_w + vp.x;
        let fy = (dy as f32) * (src_h as f32) / (vp.h as f32);
        let sy0 = (fy as usize).min(src_h - 1);
        let sy1 = (sy0 + 1).min(src_h - 1);
        let wy = ((fy - sy0 as f32) * 256.0) as u32;

        let is_scanline = (dy & 1) == 1 && vp.h >= src_h * 2;
        let scan_mul: u32 = match eff_filter {
            VideoFilter::Scanlines25 if is_scanline => 192,
            VideoFilter::Scanlines50 if is_scanline => 128,
            VideoFilter::Scanlines100 if is_scanline => 24,
            VideoFilter::CrtPhosphor if is_scanline => 156,
            _ => 256,
        };

        let dst_slice = &mut dst[out_row..out_row + vp.w];
        let src_row0 = &src[sy0 * src_w..(sy0 + 1) * src_w];

        if eff_filter == VideoFilter::Interpolation {
            let src_row1 = &src[sy1 * src_w..(sy1 + 1) * src_w];
            let scale_x = (src_w as f32) / (vp.w as f32);
            for (dx, out_px) in dst_slice.iter_mut().enumerate() {
                let fx = (dx as f32) * scale_x;
                let sx0 = (fx as usize).min(src_w - 1);
                let sx1 = (sx0 + 1).min(src_w - 1);
                let wx = ((fx - sx0 as f32) * 256.0) as u32;
                *out_px = bilerp(src_row0[sx0], src_row0[sx1], src_row1[sx0], src_row1[sx1], wx, wy);
            }
            continue;
        }

        for (dx, (out_px, &sx)) in dst_slice.iter_mut().zip(x_map.iter()).enumerate() {
            let mut pixel = src_row0[sx];
            match eff_filter {
                VideoFilter::Greyscale => {
                    let r = (pixel >> 16) & 0xFF;
                    let g = (pixel >> 8) & 0xFF;
                    let b = pixel & 0xFF;
                    let y_lum = (r * 77 + g * 150 + b * 29) >> 8;
                    pixel = (y_lum << 16) | (y_lum << 8) | y_lum;
                }
                VideoFilter::CrtPhosphor => {
                    let mut r = (pixel >> 16) & 0xFF;
                    let mut g = (pixel >> 8) & 0xFF;
                    let mut b = pixel & 0xFF;
                    match dx % 3 {
                        0 => {
                            g = (g * 220) >> 8;
                            b = (b * 210) >> 8;
                        }
                        1 => {
                            r = (r * 210) >> 8;
                            b = (b * 220) >> 8;
                        }
                        _ => {
                            r = (r * 220) >> 8;
                            g = (g * 210) >> 8;
                        }
                    }
                    pixel = (r << 16) | (g << 8) | b;
                }
                _ => {}
            }

            if scan_mul < 256 {
                let r = (((pixel >> 16) & 0xFF) * scan_mul) >> 8;
                let g = (((pixel >> 8) & 0xFF) * scan_mul) >> 8;
                let b = ((pixel & 0xFF) * scan_mul) >> 8;
                pixel = (r << 16) | (g << 8) | b;
            }
            *out_px = pixel;
        }
    }
}

#[inline]
fn bilerp(p00: u32, p10: u32, p01: u32, p11: u32, wx: u32, wy: u32) -> u32 {
    let iwx = 256 - wx;
    let iwy = 256 - wy;
    let ch = |shift: u32| -> u32 {
        let c00 = (p00 >> shift) & 0xFF;
        let c10 = (p10 >> shift) & 0xFF;
        let c01 = (p01 >> shift) & 0xFF;
        let c11 = (p11 >> shift) & 0xFF;
        let top = (c00 * iwx + c10 * wx) >> 8;
        let bot = (c01 * iwx + c11 * wx) >> 8;
        (top * iwy + bot * wy) >> 8
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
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
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 || src.len() < src_w * src_h || dst.len() != dst_w * dst_h {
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
pub fn draw_osd(
    buf: &mut [u32],
    w: usize,
    h: usize,
    message: Option<&str>,
    fps: Option<f32>,
) {
    if let Some(msg) = message {
        draw_text_on_buf(buf, w, h, 4, h as i32 - 10, msg, 0x00FF_FFFF, true);
    }
    if let Some(fps_val) = fps {
        let txt = format!("{:02.0} FPS", fps_val);
        let tx = (w as i32 - (txt.len() as i32) * 6 - 4).max(4);
        draw_text_on_buf(buf, w, h, tx, 4, &txt, 0x00FF_E868, true);
    }
}

/// Save a 32-bit `0x00RRGGBB` framebuffer to a standard 24-bit uncompressed BMP file.
pub fn save_bmp(path: &Path, buf: &[u32], w: usize, h: usize) -> std::io::Result<()> {
    let row_bytes = w * 3;
    let pad = (4 - (row_bytes % 4)) % 4;
    let stride = row_bytes + pad;
    let pixel_data_size = (stride * h) as u32;
    let file_size = 54 + pixel_data_size;

    let mut header = [0u8; 54];
    header[0] = b'B';
    header[1] = b'M';
    header[2..6].copy_from_slice(&file_size.to_le_bytes());
    header[10..14].copy_from_slice(&54u32.to_le_bytes());
    header[14..18].copy_from_slice(&40u32.to_le_bytes());
    header[18..22].copy_from_slice(&(w as u32).to_le_bytes());
    header[22..26].copy_from_slice(&(h as u32).to_le_bytes());
    header[26..28].copy_from_slice(&1u16.to_le_bytes());
    header[28..30].copy_from_slice(&24u16.to_le_bytes());
    header[34..38].copy_from_slice(&pixel_data_size.to_le_bytes());

    let mut f = File::create(path)?;
    f.write_all(&header)?;
    let mut row = vec![0u8; stride];
    for y in (0..h).rev() {
        for x in 0..w {
            let p = buf[y * w + x];
            row[x * 3] = (p & 0xFF) as u8;
            row[x * 3 + 1] = ((p >> 8) & 0xFF) as u8;
            row[x * 3 + 2] = ((p >> 16) & 0xFF) as u8;
        }
        f.write_all(&row)?;
    }
    Ok(())
}
