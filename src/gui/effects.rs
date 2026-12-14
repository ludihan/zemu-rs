use crate::config::{GuiEffect, GuiOptions};

pub const GUI_W: usize = 256;
pub const GUI_H: usize = 224;

#[derive(Clone, Copy)]
struct Snowflake {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    depth: u8, // 0..2
}

pub struct BackgroundEffects {
    rng_state: u32,
    flakes: Vec<Snowflake>,
    water_a: Vec<i16>,
    water_b: Vec<i16>,
    fire: Vec<u8>,
    smoke: Vec<u8>,
    frame: u32,
}

impl BackgroundEffects {
    pub fn new() -> Self {
        let mut fx = Self {
            rng_state: 0x5EED_BEEF,
            flakes: Vec::with_capacity(140),
            water_a: vec![0; GUI_W * GUI_H],
            water_b: vec![0; GUI_W * GUI_H],
            fire: vec![0; GUI_W * GUI_H],
            smoke: vec![0; GUI_W * GUI_H],
            frame: 0,
        };
        for _ in 0..140 {
            let x = (fx.next_rand() % GUI_W as u32) as f32;
            let y = (fx.next_rand() % GUI_H as u32) as f32;
            let depth = (fx.next_rand() % 3) as u8;
            let vy = 0.45 + (depth as f32) * 0.45 + ((fx.next_rand() % 20) as f32) * 0.02;
            let vx = (((fx.next_rand() % 100) as f32) / 100.0 - 0.35) * 0.5;
            fx.flakes.push(Snowflake { x, y, vx, vy, depth });
        }
        fx
    }

    fn next_rand(&mut self) -> u32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        x
    }

    pub fn disturb_water(&mut self, mx: i32, my: i32) {
        if mx > 1 && mx < (GUI_W as i32 - 2) && my > 1 && my < (GUI_H as i32 - 2) {
            let idx = (my as usize) * GUI_W + (mx as usize);
            self.water_a[idx] = 280;
            self.water_a[idx - 1] = 160;
            self.water_a[idx + 1] = 160;
            self.water_a[idx - GUI_W] = 160;
            self.water_a[idx + GUI_W] = 160;
        }
    }

    pub fn render(
        &mut self,
        buf: &mut [u32],
        opts: &GuiOptions,
        game_backdrop: Option<&[u32]>,
    ) {
        self.frame = self.frame.wrapping_add(1);
        let base_r = (opts.bg_r as u32) * 8;
        let base_g = (opts.bg_g as u32) * 8;
        let base_b = (opts.bg_b as u32) * 8;

        // Fill base backdrop (either darkened frozen game frame or classic indigo gradient)
        if let Some(bg) = game_backdrop {
            if bg.len() == GUI_W * GUI_H {
                for (dst, &src) in buf.iter_mut().zip(bg.iter()) {
                    let r = (((src >> 16) & 0xFF) * 3 / 8 + base_r / 3).min(255);
                    let g = (((src >> 8) & 0xFF) * 3 / 8 + base_g / 3).min(255);
                    let b = ((src & 0xFF) * 3 / 8 + base_b / 2).min(255);
                    *dst = (r << 16) | (g << 8) | b;
                }
            } else {
                self.fill_gradient(buf, base_r, base_g, base_b);
            }
        } else {
            self.fill_gradient(buf, base_r, base_g, base_b);
        }

        match opts.effect {
            GuiEffect::Snow => self.step_snow(buf),
            GuiEffect::Water => self.step_water(buf, base_r, base_g, base_b),
            GuiEffect::Burn => self.step_burn(buf),
            GuiEffect::Smoke => self.step_smoke(buf, base_r, base_g, base_b),
            GuiEffect::None => {}
        }
    }

    fn fill_gradient(&self, buf: &mut [u32], base_r: u32, base_g: u32, base_b: u32) {
        for y in 0..GUI_H {
            let t = (y as u32 * 48) / GUI_H as u32;
            let r = (base_r + t / 3).min(255);
            let g = (base_g + t / 2).min(255);
            let b = (base_b + t).min(255);
            let col = (r << 16) | (g << 8) | b;
            let row = &mut buf[y * GUI_W..(y + 1) * GUI_W];
            row.fill(col);
        }
    }

    fn step_snow(&mut self, buf: &mut [u32]) {
        let wind = ((self.frame as f32 * 0.015).sin()) * 0.25;
        let len = self.flakes.len();
        for i in 0..len {
            let mut f = self.flakes[i];
            f.x += f.vx + wind * (f.depth as f32 * 0.5 + 0.5);
            f.y += f.vy;
            if f.y >= GUI_H as f32 {
                f.y = 0.0;
                f.x = (self.next_rand() % GUI_W as u32) as f32;
            }
            if f.x < 0.0 {
                f.x += GUI_W as f32;
            } else if f.x >= GUI_W as f32 {
                f.x -= GUI_W as f32;
            }
            self.flakes[i] = f;

            let px = f.x as usize;
            let py = f.y as usize;
            if px < GUI_W && py < GUI_H {
                let col = match f.depth {
                    0 => 0x0088_98B8,
                    1 => 0x00C4_D0E8,
                    _ => 0x00FF_FFFF,
                };
                buf[py * GUI_W + px] = col;
                if f.depth == 2 && px + 1 < GUI_W && py + 1 < GUI_H {
                    buf[py * GUI_W + px + 1] = 0x00C8_D8F0;
                    buf[(py + 1) * GUI_W + px] = 0x00C8_D8F0;
                }
            }
        }
    }

    fn step_water(&mut self, buf: &mut [u32], base_r: u32, base_g: u32, base_b: u32) {
        // Periodic raindrops
        if self.frame % 9 == 0 {
            let rx = 2 + (self.next_rand() as usize % (GUI_W - 4));
            let ry = 16 + (self.next_rand() as usize % (GUI_H - 18));
            self.water_a[ry * GUI_W + rx] = 260;
        }

        for y in 1..(GUI_H - 1) {
            let row = y * GUI_W;
            for x in 1..(GUI_W - 1) {
                let idx = row + x;
                let sum = self.water_a[idx - 1] as i32
                    + self.water_a[idx + 1] as i32
                    + self.water_a[idx - GUI_W] as i32
                    + self.water_a[idx + GUI_W] as i32;
                let mut val = (sum >> 1) - self.water_b[idx] as i32;
                val -= val >> 5;
                self.water_b[idx] = val.clamp(-512, 512) as i16;
            }
        }
        std::mem::swap(&mut self.water_a, &mut self.water_b);

        for y in 1..(GUI_H - 1) {
            let row = y * GUI_W;
            for x in 1..(GUI_W - 1) {
                let idx = row + x;
                let dx = (self.water_a[idx - 1] - self.water_a[idx + 1]) as i32;
                let dy = (self.water_a[idx - GUI_W] - self.water_a[idx + GUI_W]) as i32;
                let shade = ((dx + dy) >> 2).clamp(-64, 96);
                let orig = buf[idx];
                let r = (((orig >> 16) & 0xFF) as i32 + shade + (base_r as i32 / 8)).clamp(0, 255)
                    as u32;
                let g = (((orig >> 8) & 0xFF) as i32 + shade + (base_g as i32 / 6)).clamp(0, 255)
                    as u32;
                let b = ((orig & 0xFF) as i32 + shade + 24 + (base_b as i32 / 6)).clamp(0, 255)
                    as u32;
                buf[idx] = (r << 16) | (g << 8) | b;
            }
        }
    }

    fn step_burn(&mut self, buf: &mut [u32]) {
        // Seed hot coals on bottom two rows
        for x in 0..GUI_W {
            let r = self.next_rand();
            let v = if (r & 3) == 0 {
                255
            } else {
                (r & 0xFF) as u8
            };
            self.fire[(GUI_H - 1) * GUI_W + x] = v;
            self.fire[(GUI_H - 2) * GUI_W + x] = v.saturating_sub(16);
        }

        // Propagate flames upward
        for y in 1..(GUI_H - 1) {
            for x in 0..GUI_W {
                let xl = if x == 0 { GUI_W - 1 } else { x - 1 };
                let xr = if x + 1 == GUI_W { 0 } else { x + 1 };
                let sum = self.fire[(y + 1) * GUI_W + xl] as u32
                    + self.fire[(y + 1) * GUI_W + x] as u32
                    + self.fire[(y + 1) * GUI_W + xr] as u32
                    + self.fire[(y + 1).min(GUI_H - 1) * GUI_W + x] as u32;
                let cooled = (sum / 4).saturating_sub(2);
                self.fire[y * GUI_W + x] = cooled as u8;
            }
        }

        for i in 0..(GUI_W * GUI_H) {
            let v = self.fire[i] as u32;
            if v > 12 {
                let (fr, fg, fb) = if v < 85 {
                    (v * 3, 0, 0)
                } else if v < 170 {
                    (255, (v - 85) * 3, 0)
                } else {
                    (255, 255, (v - 170) * 3)
                };
                let orig = buf[i];
                let r = (((orig >> 16) & 0xFF) + fr).min(255);
                let g = (((orig >> 8) & 0xFF) + fg).min(255);
                let b = ((orig & 0xFF) + fb).min(255);
                buf[i] = (r << 16) | (g << 8) | b;
            }
        }
    }

    fn step_smoke(&mut self, buf: &mut [u32], base_r: u32, base_g: u32, base_b: u32) {
        for x in 0..GUI_W {
            let r = self.next_rand();
            self.smoke[(GUI_H - 1) * GUI_W + x] = if (r % 5) == 0 { 220 } else { (r & 0x7F) as u8 };
        }
        let drift = if (self.frame / 4) % 2 == 0 { 1 } else { 0 };
        for y in 1..(GUI_H - 1) {
            for x in 0..GUI_W {
                let xl = if x == 0 { GUI_W - 1 } else { x - 1 };
                let xr = if x + 1 == GUI_W { 0 } else { x + 1 };
                let sx = (x + drift) % GUI_W;
                let sum = self.smoke[(y + 1) * GUI_W + xl] as u32
                    + self.smoke[(y + 1) * GUI_W + sx] as u32
                    + self.smoke[(y + 1) * GUI_W + xr] as u32
                    + self.smoke[y * GUI_W + x] as u32;
                self.smoke[y * GUI_W + x] = (sum / 4).saturating_sub(1) as u8;
            }
        }
        for i in 0..(GUI_W * GUI_H) {
            let s = self.smoke[i] as u32 / 2;
            let orig = buf[i];
            let r = (((orig >> 16) & 0xFF) + s + base_r / 8).min(255);
            let g = (((orig >> 8) & 0xFF) + s + base_g / 8).min(255);
            let b = ((orig & 0xFF) + s + base_b / 6).min(255);
            buf[i] = (r << 16) | (g << 8) | b;
        }
    }
}
