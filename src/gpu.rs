//! Cross-platform GPU renderer powered by `glutin` + `glutin-winit` + `glow`.
//! Handles both software-rendered frames (via texture upload) and HW-rendered libretro OpenGL FBOs
//! directly on the GPU, with all video filters implemented in a GLSL fragment shader.

use crate::config::VideoFilter;
use crate::video::Viewport;
use glow::HasContext;
use glutin::config::ConfigTemplateBuilder;
use glutin::context::{ContextApi, ContextAttributesBuilder, PossiblyCurrentContext, Version};
use glutin::display::GetGlDisplay;
use glutin::prelude::*;
use glutin::surface::{Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface};
use glutin_winit::DisplayBuilder;
use raw_window_handle::HasWindowHandle;
use std::ffi::{CStr, CString, c_char};
use std::num::NonZeroU32;
use std::sync::{Mutex, OnceLock};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes};

const VERT_SRC: &str = r#"#version 330 core
out vec2 v_uv;
void main() {
    vec2 pos = vec2((gl_VertexID == 1) ? 3.0 : -1.0, (gl_VertexID == 2) ? 3.0 : -1.0);
    v_uv = (pos + 1.0) * 0.5;
    v_uv.y = 1.0 - v_uv.y;
    gl_Position = vec4(pos, 0.0, 1.0);
}
"#;

const FRAG_SRC: &str = r#"#version 330 core
in vec2 v_uv;
out vec4 o_color;

uniform sampler2D u_tex;
uniform vec2 u_src_size;
uniform vec2 u_tex_scale;
uniform vec2 u_vp_size;
uniform int u_filter;
uniform int u_flip_y;

vec3 fetch_px(vec2 p) {
    vec2 clamped = clamp(floor(p), vec2(0.0), u_src_size - vec2(1.0));
    vec2 uv = (clamped + 0.5) / u_src_size * u_tex_scale;
    if (u_flip_y != 0) uv.y = u_tex_scale.y - uv.y;
    return texture(u_tex, uv).rgb;
}

bool eq(vec3 a, vec3 b) {
    return all(lessThan(abs(a - b), vec3(0.004)));
}

void main() {
    vec2 uv = v_uv * u_tex_scale;
    if (u_flip_y != 0) {
        uv.y = u_tex_scale.y - uv.y;
    }

    vec3 col;
    if (u_filter == 5) {
        // Scale2x (EPX)
        vec2 fp = v_uv * u_src_size;
        vec2 cell = floor(fp);
        vec2 sub = fract(fp);
        vec3 B = fetch_px(cell + vec2(0.0, -1.0));
        vec3 D = fetch_px(cell + vec2(-1.0, 0.0));
        vec3 E = fetch_px(cell);
        vec3 F = fetch_px(cell + vec2(1.0, 0.0));
        vec3 H = fetch_px(cell + vec2(0.0, 1.0));
        if (!eq(B, H) && !eq(D, F)) {
            if (sub.x < 0.5 && sub.y < 0.5) col = eq(D, B) ? D : E;
            else if (sub.x >= 0.5 && sub.y < 0.5) col = eq(B, F) ? F : E;
            else if (sub.x < 0.5 && sub.y >= 0.5) col = eq(D, H) ? D : E;
            else col = eq(H, F) ? F : E;
        } else {
            col = E;
        }
    } else if (u_filter == 6) {
        // SuperEagle
        vec2 fp = v_uv * u_src_size;
        vec2 cell = floor(fp);
        vec2 sub = fract(fp);
        vec3 c0 = fetch_px(cell + vec2(-1.0, -1.0));
        vec3 c1 = fetch_px(cell + vec2(0.0, -1.0));
        vec3 c2 = fetch_px(cell + vec2(1.0, -1.0));
        vec3 c3 = fetch_px(cell + vec2(-1.0, 0.0));
        vec3 c4 = fetch_px(cell);
        vec3 c5 = fetch_px(cell + vec2(1.0, 0.0));
        vec3 c6 = fetch_px(cell + vec2(-1.0, 1.0));
        vec3 c7 = fetch_px(cell + vec2(0.0, 1.0));
        vec3 c8 = fetch_px(cell + vec2(1.0, 1.0));
        if (sub.x < 0.5 && sub.y < 0.5) {
            col = (eq(c1, c3) && !eq(c1, c7) && !eq(c3, c5)) ? mix(c1, c4, 0.5)
                : (eq(c0, c4) && eq(c1, c3)) ? mix(c4, c1, 0.5) : c4;
        } else if (sub.x >= 0.5 && sub.y < 0.5) {
            col = (eq(c1, c5) && !eq(c1, c7) && !eq(c3, c5)) ? mix(c1, c4, 0.5)
                : (eq(c2, c4) && eq(c1, c5)) ? mix(c4, c5, 0.5) : c4;
        } else if (sub.x < 0.5 && sub.y >= 0.5) {
            col = (eq(c7, c3) && !eq(c1, c7) && !eq(c3, c5)) ? mix(c7, c4, 0.5)
                : (eq(c6, c4) && eq(c7, c3)) ? mix(c4, c3, 0.5) : c4;
        } else {
            col = (eq(c7, c5) && !eq(c1, c7) && !eq(c3, c5)) ? mix(c7, c4, 0.5)
                : (eq(c8, c4) && eq(c7, c5)) ? mix(c4, c7, 0.5) : c4;
        }
    } else {
        col = texture(u_tex, uv).rgb;
    }

    // Scanlines & CRT phosphor
    bool odd_row = (int(gl_FragCoord.y) & 1) == 1 && u_vp_size.y >= u_src_size.y * 2.0;
    if (u_filter == 1 && odd_row) col *= 0.75;
    else if (u_filter == 2 && odd_row) col *= 0.50;
    else if (u_filter == 3 && odd_row) col *= 0.12;
    else if (u_filter == 7) {
        int subx = int(gl_FragCoord.x) % 3;
        if (subx == 0) col *= vec3(1.0, 0.86, 0.82);
        else if (subx == 1) col *= vec3(0.82, 1.0, 0.86);
        else col *= vec3(0.86, 0.82, 1.0);
        if (odd_row) col *= 0.62;
    } else if (u_filter == 8) {
        float lum = dot(col, vec3(0.299, 0.587, 0.114));
        col = vec3(lum);
    }

    o_color = vec4(col, 1.0);
}
"#;

/// Global bridge allowing `RETRO_ENVIRONMENT_SET_HW_RENDER` to resolve GL symbols from `glutin`
/// and query the active FBO ID without threading raw pointers across libretro C callbacks.
static GL_PROC_RESOLVER: OnceLock<Mutex<Option<Box<dyn Fn(&CStr) -> *const std::ffi::c_void + Send>>>> =
    OnceLock::new();
static ACTIVE_HW_FBO_ID: OnceLock<Mutex<usize>> = OnceLock::new();

pub fn resolve_gl_proc(sym: *const c_char) -> *const std::ffi::c_void {
    if sym.is_null() {
        return std::ptr::null();
    }
    let cstr = unsafe { CStr::from_ptr(sym) };
    GL_PROC_RESOLVER
        .get()
        .and_then(|m| m.lock().ok())
        .and_then(|opt| opt.as_ref().map(|f| f(cstr)))
        .unwrap_or(std::ptr::null())
}

pub fn active_hw_fbo_id() -> usize {
    ACTIVE_HW_FBO_ID
        .get()
        .and_then(|m| m.lock().ok())
        .map(|v| *v)
        .unwrap_or(0)
}

fn set_active_hw_fbo_id(id: usize) {
    let m = ACTIVE_HW_FBO_ID.get_or_init(|| Mutex::new(0));
    if let Ok(mut g) = m.lock() {
        *g = id;
    }
}

pub struct GpuRenderer {
    gl: glow::Context,
    gl_context: PossiblyCurrentContext,
    gl_surface: Surface<WindowSurface>,
    program: glow::Program,
    vao: glow::VertexArray,
    sw_tex: glow::Texture,
    sw_tex_w: u32,
    sw_tex_h: u32,
    rgba_scratch: Vec<u8>,
    surface_size: (u32, u32),

    // Uniform locations
    u_src_size: Option<glow::UniformLocation>,
    u_tex_scale: Option<glow::UniformLocation>,
    u_vp_size: Option<glow::UniformLocation>,
    u_filter: Option<glow::UniformLocation>,
    u_flip_y: Option<glow::UniformLocation>,

    // Optional HW-render FBO for `RETRO_ENVIRONMENT_SET_HW_RENDER`
    hw_fbo: Option<glow::Framebuffer>,
    hw_tex: Option<glow::Texture>,
    hw_depth_rb: Option<glow::Renderbuffer>,
    hw_fbo_w: u32,
    hw_fbo_h: u32,
}

impl GpuRenderer {
    pub fn new(
        event_loop: &ActiveEventLoop,
        window_attrs: WindowAttributes,
    ) -> Result<(Self, Window), String> {
        let template = ConfigTemplateBuilder::new().with_alpha_size(8);
        let display_builder = DisplayBuilder::new().with_window_attributes(Some(window_attrs));

        let (window, gl_config) = display_builder
            .build(event_loop, template, |configs| {
                configs
                    .reduce(|accum, cfg| {
                        if cfg.num_samples() < accum.num_samples() {
                            cfg
                        } else {
                            accum
                        }
                    })
                    .unwrap()
            })
            .map_err(|e| format!("glutin display build failed: {}", e))?;

        let window = window.ok_or("glutin did not return a window")?;
        let raw_window_handle = window
            .window_handle()
            .map_err(|e| format!("window handle error: {}", e))?
            .as_raw();
        let gl_display = gl_config.display();

        let ctx_attrs_core = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
            .build(Some(raw_window_handle));
        let ctx_attrs_fallback = ContextAttributesBuilder::new().build(Some(raw_window_handle));

        // SAFETY: Standard glutin context creation with valid display & window handle.
        let not_current = unsafe {
            gl_display
                .create_context(&gl_config, &ctx_attrs_core)
                .or_else(|_| gl_display.create_context(&gl_config, &ctx_attrs_fallback))
                .map_err(|e| format!("create GL context failed: {}", e))?
        };

        let size = window.inner_size();
        let w = NonZeroU32::new(size.width.max(1)).unwrap();
        let h = NonZeroU32::new(size.height.max(1)).unwrap();
        let surf_attrs = SurfaceAttributesBuilder::<WindowSurface>::new().build(
            raw_window_handle,
            w,
            h,
        );
        // SAFETY: Window handle is live and matches `gl_config`.
        let gl_surface = unsafe {
            gl_display
                .create_window_surface(&gl_config, &surf_attrs)
                .map_err(|e| format!("create GL surface failed: {}", e))?
        };

        let gl_context = not_current
            .make_current(&gl_surface)
            .map_err(|e| format!("make_current failed: {}", e))?;
        let _ = gl_surface.set_swap_interval(&gl_context, SwapInterval::Wait(NonZeroU32::new(1).unwrap()));

        // Register cross-platform `get_proc_address` resolver for libretro HW cores
        let display_for_cb = gl_display.clone();
        let resolver_lock = GL_PROC_RESOLVER.get_or_init(|| Mutex::new(None));
        if let Ok(mut g) = resolver_lock.lock() {
            *g = Some(Box::new(move |sym: &CStr| {
                display_for_cb.get_proc_address(sym)
            }));
        }

        // SAFETY: `gl_context` is current on this thread.
        let gl = unsafe {
            glow::Context::from_loader_function(|s| {
                CString::new(s)
                    .map(|cs| gl_display.get_proc_address(&cs))
                    .unwrap_or(std::ptr::null())
            })
        };

        let (program, vao, sw_tex, u_src_size, u_tex_scale, u_vp_size, u_filter, u_flip_y) =
            unsafe {
                let prog = compile_program(&gl)?;
                let vao = gl.create_vertex_array().map_err(|e| e.to_string())?;
                let tex = gl.create_texture().map_err(|e| e.to_string())?;
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_WRAP_S,
                    glow::CLAMP_TO_EDGE as i32,
                );
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_WRAP_T,
                    glow::CLAMP_TO_EDGE as i32,
                );
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MIN_FILTER,
                    glow::NEAREST as i32,
                );
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MAG_FILTER,
                    glow::NEAREST as i32,
                );
                let u_src_size = gl.get_uniform_location(prog, "u_src_size");
                let u_tex_scale = gl.get_uniform_location(prog, "u_tex_scale");
                let u_vp_size = gl.get_uniform_location(prog, "u_vp_size");
                let u_filter = gl.get_uniform_location(prog, "u_filter");
                let u_flip_y = gl.get_uniform_location(prog, "u_flip_y");
                (prog, vao, tex, u_src_size, u_tex_scale, u_vp_size, u_filter, u_flip_y)
            };

        Ok((
            Self {
                gl,
                gl_context,
                gl_surface,
                program,
                vao,
                sw_tex,
                sw_tex_w: 0,
                sw_tex_h: 0,
                rgba_scratch: Vec::new(),
                surface_size: (size.width, size.height),
                u_src_size,
                u_tex_scale,
                u_vp_size,
                u_filter,
                u_flip_y,
                hw_fbo: None,
                hw_tex: None,
                hw_depth_rb: None,
                hw_fbo_w: 0,
                hw_fbo_h: 0,
            },
            window,
        ))
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || self.surface_size == (width, height) {
            return;
        }
        if let (Some(nw), Some(nh)) = (NonZeroU32::new(width), NonZeroU32::new(height)) {
            self.gl_surface.resize(&self.gl_context, nw, nh);
            self.surface_size = (width, height);
        }
    }

    /// Ensure an OpenGL FBO exists for `RETRO_ENVIRONMENT_SET_HW_RENDER` cores and bind it.
    pub fn ensure_hw_fbo(&mut self, w: u32, h: u32, depth: bool, stencil: bool) {
        let w = w.max(64);
        let h = h.max(64);
        if self.hw_fbo.is_some() && w <= self.hw_fbo_w && h <= self.hw_fbo_h {
            return;
        }
        let nw = w.max(self.hw_fbo_w);
        let nh = h.max(self.hw_fbo_h);
        unsafe {
            let fbo = match self.hw_fbo {
                Some(f) => f,
                None => {
                    let f = self.gl.create_framebuffer().expect("create FBO");
                    self.hw_fbo = Some(f);
                    f
                }
            };
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));

            let tex = match self.hw_tex {
                Some(t) => t,
                None => {
                    let t = self.gl.create_texture().expect("create FBO tex");
                    self.hw_tex = Some(t);
                    t
                }
            };
            self.gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            self.gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA as i32,
                nw as i32,
                nh as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            self.gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::NEAREST as i32,
            );
            self.gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::NEAREST as i32,
            );
            self.gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(tex),
                0,
            );

            if depth || stencil {
                let rb = match self.hw_depth_rb {
                    Some(r) => r,
                    None => {
                        let r = self.gl.create_renderbuffer().expect("create FBO rb");
                        self.hw_depth_rb = Some(r);
                        r
                    }
                };
                self.gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rb));
                let fmt = if stencil {
                    glow::DEPTH24_STENCIL8
                } else {
                    glow::DEPTH_COMPONENT16
                };
                self.gl
                    .renderbuffer_storage(glow::RENDERBUFFER, fmt, nw as i32, nh as i32);
                let att = if stencil {
                    glow::DEPTH_STENCIL_ATTACHMENT
                } else {
                    glow::DEPTH_ATTACHMENT
                };
                self.gl.framebuffer_renderbuffer(
                    glow::FRAMEBUFFER,
                    att,
                    glow::RENDERBUFFER,
                    Some(rb),
                );
            }
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            set_active_hw_fbo_id(fbo.0.get() as usize);
        }
        self.hw_fbo_w = nw;
        self.hw_fbo_h = nh;
    }

    pub fn bind_hw_fbo(&self) {
        if let Some(fbo) = self.hw_fbo {
            unsafe {
                self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            }
        }
    }

    pub fn destroy_hw_fbo(&mut self) {
        set_active_hw_fbo_id(0);
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            if let Some(rb) = self.hw_depth_rb.take() {
                self.gl.delete_renderbuffer(rb);
            }
            if let Some(t) = self.hw_tex.take() {
                self.gl.delete_texture(t);
            }
            if let Some(f) = self.hw_fbo.take() {
                self.gl.delete_framebuffer(f);
            }
        }
        self.hw_fbo_w = 0;
        self.hw_fbo_h = 0;
    }

    /// Read back the HW FBO to CPU `0x00RRGGBB` only on demand (for screenshots or GUI backdrop).
    pub fn readback_hw_fbo(
        &mut self,
        w: usize,
        h: usize,
        bottom_left_origin: bool,
        out_xrgb: &mut Vec<u32>,
    ) {
        let Some(fbo) = self.hw_fbo else {
            return;
        };
        if w == 0 || h == 0 {
            return;
        }
        self.rgba_scratch.resize(w * h * 4, 0);
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            self.gl.read_pixels(
                0,
                0,
                w as i32,
                h as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut self.rgba_scratch)),
            );
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        out_xrgb.resize(w * h, 0);
        for y in 0..h {
            let src_y = if bottom_left_origin { h - 1 - y } else { y };
            let src_row = &self.rgba_scratch[src_y * w * 4..(src_y + 1) * w * 4];
            let dst_row = &mut out_xrgb[y * w..(y + 1) * w];
            for (dst, px) in dst_row.iter_mut().zip(src_row.chunks_exact(4)) {
                *dst = ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32);
            }
        }
    }

    /// Upload a CPU `0x00RRGGBB` buffer and draw it to the screen via our GLSL filter shader.
    #[allow(clippy::too_many_arguments)]
    pub fn present_xrgb(
        &mut self,
        win_w: usize,
        win_h: usize,
        src: &[u32],
        src_w: usize,
        src_h: usize,
        vp: Viewport,
        filter: VideoFilter,
        apply_filter: bool,
    ) {
        if src_w == 0 || src_h == 0 || src.len() < src_w * src_h {
            return;
        }
        self.rgba_scratch.resize(src_w * src_h * 4, 255);
        for (dst, &p) in self
            .rgba_scratch
            .chunks_exact_mut(4)
            .zip(src[..src_w * src_h].iter())
        {
            dst[0] = ((p >> 16) & 0xFF) as u8;
            dst[1] = ((p >> 8) & 0xFF) as u8;
            dst[2] = (p & 0xFF) as u8;
            dst[3] = 255;
        }

        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.sw_tex));
            if self.sw_tex_w != src_w as u32 || self.sw_tex_h != src_h as u32 {
                self.gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA as i32,
                    src_w as i32,
                    src_h as i32,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(&self.rgba_scratch)),
                );
                self.sw_tex_w = src_w as u32;
                self.sw_tex_h = src_h as u32;
            } else {
                self.gl.tex_sub_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    0,
                    0,
                    src_w as i32,
                    src_h as i32,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(&self.rgba_scratch)),
                );
            }
        }

        self.draw_texture_and_swap(
            self.sw_tex,
            win_w,
            win_h,
            src_w,
            src_h,
            (1.0, 1.0),
            vp,
            filter,
            apply_filter,
            false,
        );
    }

    /// Directly present the HW-rendered FBO color texture on the GPU (zero CPU readback!).
    #[allow(clippy::too_many_arguments)]
    pub fn present_hw_fbo(
        &mut self,
        win_w: usize,
        win_h: usize,
        src_w: usize,
        src_h: usize,
        vp: Viewport,
        filter: VideoFilter,
        bottom_left_origin: bool,
    ) {
        let Some(tex) = self.hw_tex else {
            return;
        };
        let sx = (src_w as f32 / self.hw_fbo_w.max(1) as f32).clamp(0.0, 1.0);
        let sy = (src_h as f32 / self.hw_fbo_h.max(1) as f32).clamp(0.0, 1.0);
        self.draw_texture_and_swap(
            tex,
            win_w,
            win_h,
            src_w,
            src_h,
            (sx, sy),
            vp,
            filter,
            true,
            bottom_left_origin,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_texture_and_swap(
        &self,
        tex: glow::Texture,
        win_w: usize,
        win_h: usize,
        src_w: usize,
        src_h: usize,
        tex_scale: (f32, f32),
        vp: Viewport,
        filter: VideoFilter,
        apply_filter: bool,
        flip_y: bool,
    ) {
        let eff = if apply_filter { filter } else { VideoFilter::None };
        let filter_id: i32 = match eff {
            VideoFilter::None => 0,
            VideoFilter::Scanlines25 => 1,
            VideoFilter::Scanlines50 => 2,
            VideoFilter::Scanlines100 => 3,
            VideoFilter::Interpolation => 4,
            VideoFilter::Scale2x => 5,
            VideoFilter::SuperEagle => 6,
            VideoFilter::CrtPhosphor => 7,
            VideoFilter::Greyscale => 8,
        };
        let gl_filter = if eff == VideoFilter::Interpolation {
            glow::LINEAR as i32
        } else {
            glow::NEAREST as i32
        };

        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            self.gl.disable(glow::DEPTH_TEST);
            self.gl.disable(glow::STENCIL_TEST);
            self.gl.disable(glow::CULL_FACE);
            self.gl.disable(glow::SCISSOR_TEST);
            self.gl.disable(glow::BLEND);
            self.gl.viewport(0, 0, win_w as i32, win_h as i32);
            self.gl.clear_color(0.0, 0.0, 0.0, 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT);

            let gl_y = (win_h as i32 - vp.y as i32 - vp.h as i32).max(0);
            self.gl
                .viewport(vp.x as i32, gl_y, vp.w as i32, vp.h as i32);

            self.gl.use_program(Some(self.program));
            self.gl.active_texture(glow::TEXTURE0);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            self.gl
                .tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, gl_filter);
            self.gl
                .tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, gl_filter);

            self.gl.uniform_2_f32(
                self.u_src_size.as_ref(),
                src_w as f32,
                src_h as f32,
            );
            self.gl
                .uniform_2_f32(self.u_tex_scale.as_ref(), tex_scale.0, tex_scale.1);
            self.gl
                .uniform_2_f32(self.u_vp_size.as_ref(), vp.w as f32, vp.h as f32);
            self.gl.uniform_1_i32(self.u_filter.as_ref(), filter_id);
            self.gl
                .uniform_1_i32(self.u_flip_y.as_ref(), i32::from(flip_y));

            self.gl.bind_vertex_array(Some(self.vao));
            self.gl.draw_arrays(glow::TRIANGLES, 0, 3);
            self.gl.bind_vertex_array(None);
            self.gl.use_program(None);
        }

        let _ = self.gl_surface.swap_buffers(&self.gl_context);
    }
}

impl Drop for GpuRenderer {
    fn drop(&mut self) {
        self.destroy_hw_fbo();
        unsafe {
            self.gl.delete_texture(self.sw_tex);
            self.gl.delete_vertex_array(self.vao);
            self.gl.delete_program(self.program);
        }
    }
}

unsafe fn compile_program(gl: &glow::Context) -> Result<glow::Program, String> {
    unsafe {
        let vs = gl.create_shader(glow::VERTEX_SHADER).map_err(|e| e.to_string())?;
        gl.shader_source(vs, VERT_SRC);
        gl.compile_shader(vs);
        if !gl.get_shader_compile_status(vs) {
            let log = gl.get_shader_info_log(vs);
            gl.delete_shader(vs);
            return Err(format!("vertex shader error: {}", log));
        }

        let fs = gl.create_shader(glow::FRAGMENT_SHADER).map_err(|e| e.to_string())?;
        gl.shader_source(fs, FRAG_SRC);
        gl.compile_shader(fs);
        if !gl.get_shader_compile_status(fs) {
            let log = gl.get_shader_info_log(fs);
            gl.delete_shader(vs);
            gl.delete_shader(fs);
            return Err(format!("fragment shader error: {}", log));
        }

        let prog = gl.create_program().map_err(|e| e.to_string())?;
        gl.attach_shader(prog, vs);
        gl.attach_shader(prog, fs);
        gl.link_program(prog);
        gl.delete_shader(vs);
        gl.delete_shader(fs);
        if !gl.get_program_link_status(prog) {
            let log = gl.get_program_info_log(prog);
            gl.delete_program(prog);
            return Err(format!("shader link error: {}", log));
        }
        Ok(prog)
    }
}
