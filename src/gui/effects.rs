use crate::config::{GuiEffect, GuiOptions};

pub const BASE_GUI_W: usize = 256;
pub const BASE_GUI_H: usize = 224;

#[derive(Clone, Copy)]
struct Snowflake {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    depth: u8, // 0 = far, 1 = mid, 2 = near
}

pub struct BackgroundEffects {
    rng_state: u32,
    width: usize,
    height: usize,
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
            width: BASE_GUI_W,
            height: BASE_GUI_H,
            flakes: Vec::new(),
            water_a: vec![0; BASE_GUI_W * BASE_GUI_H],
            water_b: vec![0; BASE_GUI_W * BASE_GUI_H],
            fire: vec![0; BASE_GUI_W * BASE_GUI_H],
            smoke: vec![0; BASE_GUI_W * BASE_GUI_H],
            frame: 0,
        };
        fx.reseed_flakes(BASE_GUI_W, BASE_GUI_H);
        fx
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        let w = w.max(64);
        let h = h.max(64);
        if self.width == w && self.height == h {
            return;
        }
        self.width = w;
        self.height = h;
        let len = w * h;
        self.water_a.clear();
        self.water_a.resize(len, 0);
        self.water_b.clear();
        self.water_b.resize(len, 0);
        self.fire.clear();
        self.fire.resize(len, 0);
        self.smoke.clear();
        self.smoke.resize(len, 0);
        self.reseed_flakes(w, h);
    }

    fn reseed_flakes(&mut self, w: usize, h: usize) {
        // Scale snowflake count proportionally with area so widescreen has even snow density
        let target = ((w * h) / 520).clamp(90, 320);
        self.flakes.clear();
        self.flakes.reserve(target);
        for _ in 0..target {
            let x = (self.next_rand() % w as u32) as f32;
            let y = (self.next_rand() % h as u32) as f32;
            let depth = (self.next_rand() % 3) as u8;
            let vy = 0.28 + (depth as f32) * 0.28 + ((self.next_rand() % 16) as f32) * 0.015;
            let vx = (((self.next_rand() % 100) as f32) / 100.0 - 0.5) * 0.35;
            self.flakes.push(Snowflake { x, y, vx, vy, depth });
        }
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
        let w = self.width;
        let h = self.height;
        if mx > 2 && mx < (w as i32 - 3) && my > 14 && my < (h as i32 - 3) {
            let idx = (my as usize) * w + (mx as usize);
            if idx + w < self.water_a.len() {
                self.water_a[idx] = 220;
                self.water_a[idx - 1] = 140;
                self.water_a[idx + 1] = 140;
                self.water_a[idx - w] = 140;
                self.water_a[idx + w] = 140;
            }
        }
    }

    pub fn render(
        &mut self,
        buf: &mut [u32],
        w: usize,
        h: usize,
        opts: &GuiOptions,
        game_backdrop: Option<&[u32]>,
    ) {
        self.resize(w, h);
        self.frame = self.frame.wrapping_add(1);
        let base_r = (opts.bg_r as u32) * 7;
        let base_g = (opts.bg_g as u32) * 7;
        let base_b = (opts.bg_b as u32) * 8;

        if let Some(bg) = game_backdrop {
            if bg.len() == w * h {
                for (dst, &src) in buf.iter_mut().zip(bg.iter()) {
                    let r = (((src >> 16) & 0xFF) * 5 / 16 + base_r / 4).min(255);
                    let g = (((src >> 8) & 0xFF) * 5 / 16 + base_g / 4).min(255);
                    let b = ((src & 0xFF) * 5 / 16 + base_b / 2).min(255);
                    *dst = (r << 16) | (g << 8) | b;
                }
            } else {
                self.fill_gradient(buf, w, h, base_r, base_g, base_b);
            }
        } else {
            self.fill_gradient(buf, w, h, base_r, base_g, base_b);
        }

        match opts.effect {
            GuiEffect::Snow => self.step_snow(buf, w, h),
            GuiEffect::Water => self.step_water(buf, w, h, base_r, base_g, base_b),
            GuiEffect::Burn => self.step_burn(buf, w, h),
            GuiEffect::Smoke => self.step_smoke(buf, w, h, base_r, base_g, base_b),
            GuiEffect::None => {}
        }
    }

    fn fill_gradient(&self, buf: &mut [u32], w: usize, h: usize, base_r: u32, base_g: u32, base_b: u32) {
        for y in 0..h {
            let t = (y as u32 * 64) / h.max(1) as u32;
            let scan = if (y & 1) == 0 { 0 } else { 4 };
            let r = (base_r / 2 + t / 4).saturating_sub(scan).min(255);
            let g = (base_g / 2 + t * 3 / 8).saturating_sub(scan).min(255);
            let b = (base_b * 3 / 4 + t + 14).saturating_sub(scan).min(255);
            let col = (r << 16) | (g << 8) | b;
            let row = &mut buf[y * w..(y + 1) * w];
            row.fill(col);
        }
    }

    #[inline]
    fn blend_over(dst: u32, src: u32, alpha: u32) -> u32 {
        let inv = 256 - alpha;
        let r = ((((src >> 16) & 0xFF) * alpha) + (((dst >> 16) & 0xFF) * inv)) >> 8;
        let g = ((((src >> 8) & 0xFF) * alpha) + (((dst >> 8) & 0xFF) * inv)) >> 8;
        let b = (((src & 0xFF) * alpha) + ((dst & 0xFF) * inv)) >> 8;
        (r << 16) | (g << 8) | b
    }

    fn step_snow(&mut self, buf: &mut [u32], w: usize, h: usize) {
        let wind = (self.frame as f32 * 0.012).sin() * 0.22;
        let len = self.flakes.len();
        for i in 0..len {
            let mut f = self.flakes[i];
            f.x += f.vx + wind * (f.depth as f32 * 0.45 + 0.35);
            f.y += f.vy;
            if f.y >= h as f32 {
                f.y = 14.0;
                f.x = (self.next_rand() % w as u32) as f32;
            }
            if f.x < 0.0 {
                f.x += w as f32;
            } else if f.x >= w as f32 {
                f.x -= w as f32;
            }
            self.flakes[i] = f;

            let px = f.x as usize;
            let py = f.y as usize;
            if px < w && py < h {
                let idx = py * w + px;
                match f.depth {
                    0 => buf[idx] = Self::blend_over(buf[idx], 0x00A8_B8E8, 120),
                    1 => buf[idx] = Self::blend_over(buf[idx], 0x00D8_E4FF, 196),
                    _ => {
                        buf[idx] = 0x00F4_F8FF;
                        if px > 0 {
                            buf[idx - 1] = Self::blend_over(buf[idx - 1], 0x00C8_D8FF, 96);
                        }
                        if px + 1 < w {
                            buf[idx + 1] = Self::blend_over(buf[idx + 1], 0x00C8_D8FF, 96);
                        }
                        if py > 0 {
                            buf[idx - w] = Self::blend_over(buf[idx - w], 0x00C8_D8FF, 96);
                        }
                        if py + 1 < h {
                            buf[idx + w] = Self::blend_over(buf[idx + w], 0x00C8_D8FF, 96);
                        }
                    }
                }
            }
        }
    }

    fn step_water(&mut self, buf: &mut [u32], w: usize, h: usize, base_r: u32, base_g: u32, base_b: u32) {
        if self.frame % 14 == 0 && w > 8 && h > 22 {
            let rx = 3 + (self.next_rand() as usize % (w - 6));
            let ry = 16 + (self.next_rand() as usize % (h - 20));
            let idx = ry * w + rx;
            self.water_a[idx] = 220;
            self.water_a[idx - 1] = 110;
            self.water_a[idx + 1] = 110;
            self.water_a[idx - w] = 110;
            self.water_a[idx + w] = 110;
        }

        for y in 1..(h - 1) {
            let row = y * w;
            for x in 1..(w - 1) {
                let idx = row + x;
                let sum = self.water_a[idx - 1] as i32
                    + self.water_a[idx + 1] as i32
                    + self.water_a[idx - w] as i32
                    + self.water_a[idx + w] as i32;
                let mut val = (sum >> 1) - self.water_b[idx] as i32;
                val -= val >> 5;
                self.water_b[idx] = val.clamp(-400, 400) as i16;
            }
        }
        std::mem::swap(&mut self.water_a, &mut self.water_b);

        for y in 1..(h - 1) {
            let row = y * w;
            for x in 1..(w - 1) {
                let idx = row + x;
                let dx = (self.water_a[idx - 1] - self.water_a[idx + 1]) as i32;
                let dy = (self.water_a[idx - w] - self.water_a[idx + w]) as i32;
                let shade = ((dx + dy) >> 3).clamp(-40, 72);
                let orig = buf[idx];
                let r = (((orig >> 16) & 0xFF) as i32 + shade / 2 + (base_r as i32 / 12))
                    .clamp(0, 255) as u32;
                let g = (((orig >> 8) & 0xFF) as i32 + shade + (base_g as i32 / 10))
                    .clamp(0, 255) as u32;
                let b = ((orig & 0xFF) as i32 + shade + 18 + (base_b as i32 / 10))
                    .clamp(0, 255) as u32;
                buf[idx] = (r << 16) | (g << 8) | b;
            }
        }
    }

    fn step_burn(&mut self, buf: &mut [u32], w: usize, h: usize) {
        for x in 0..w {
            let r = self.next_rand();
            let v = if (r % 3) == 0 {
                245
            } else {
                (r & 0xDF) as u8
            };
            self.fire[(h - 1) * w + x] = v;
            self.fire[(h - 2) * w + x] = v.saturating_sub(10);
        }

        for y in 1..(h - 1) {
            for x in 0..w {
                let xl = if x == 0 { w - 1 } else { x - 1 };
                let xr = if x + 1 == w { 0 } else { x + 1 };
                let sum = self.fire[(y + 1) * w + xl] as u32
                    + self.fire[(y + 1) * w + x] as u32
                    + self.fire[(y + 1) * w + xr] as u32
                    + self.fire[y * w + x] as u32;
                let cooled = (sum / 4).saturating_sub(2);
                self.fire[y * w + x] = cooled as u8;
            }
        }

        for i in 0..(w * h) {
            let v = self.fire[i] as u32;
            if v > 10 {
                let (fr, fg, fb) = if v < 90 {
                    (v * 28 / 10, v / 4, 0)
                } else if v < 175 {
                    (255, (v - 90) * 3, 0)
                } else {
                    (255, 255, (v - 175) * 3)
                };
                let fire_col = (fr.min(255) << 16) | (fg.min(255) << 8) | fb.min(255);
                let alpha = (v * 256 / 220).min(240);
                buf[i] = Self::blend_over(buf[i], fire_col, alpha);
            }
        }
    }

    fn step_smoke(&mut self, buf: &mut [u32], w: usize, h: usize, base_r: u32, base_g: u32, base_b: u32) {
        for x in 0..w {
            let r = self.next_rand();
            self.smoke[(h - 1) * w + x] = if (r % 6) == 0 { 200 } else { (r & 0x6F) as u8 };
        }
        let drift = if (self.frame / 5) % 2 == 0 { 1 } else { 0 };
        for y in 1..(h - 1) {
            for x in 0..w {
                let xl = if x == 0 { w - 1 } else { x - 1 };
                let xr = if x + 1 == w { 0 } else { x + 1 };
                let sx = (x + drift) % w;
                let sum = self.smoke[(y + 1) * w + xl] as u32
                    + self.smoke[(y + 1) * w + sx] as u32
                    + self.smoke[(y + 1) * w + xr] as u32
                    + self.smoke[y * w + x] as u32;
                self.smoke[y * w + x] = (sum / 4).saturating_sub(1) as u8;
            }
        }
        for i in 0..(w * h) {
            let s = self.smoke[i] as u32;
            if s > 8 {
                let smoke_col = ((base_r + 120).min(255) << 16)
                    | ((base_g + 130).min(255) << 8)
                    | (base_b + 160).min(255);
                buf[i] = Self::blend_over(buf[i], smoke_col, (s * 3 / 4).min(160));
            }
        }
    }
}
