//! Isolated RAII OpenGL/EGL offscreen FBO renderer for `RETRO_ENVIRONMENT_SET_HW_RENDER`.

use super::sys::*;
use libloading::{Library, Symbol};
use std::ffi::{c_char, c_int, c_uint, c_void};
use std::sync::{Mutex, OnceLock};

type EglDisplay = *mut c_void;
type EglConfig = *mut c_void;
type EglContext = *mut c_void;
type EglSurface = *mut c_void;

const EGL_DEFAULT_DISPLAY: *mut c_void = std::ptr::null_mut();
const EGL_NO_DISPLAY: EglDisplay = std::ptr::null_mut();
const EGL_NO_CONTEXT: EglContext = std::ptr::null_mut();
const EGL_NO_SURFACE: EglSurface = std::ptr::null_mut();
const EGL_NONE: c_int = 0x3038;
const EGL_SURFACE_TYPE: c_int = 0x3033;
const EGL_PBUFFER_BIT: c_int = 0x0001;
const EGL_RED_SIZE: c_int = 0x3024;
const EGL_GREEN_SIZE: c_int = 0x3023;
const EGL_BLUE_SIZE: c_int = 0x3022;
const EGL_ALPHA_SIZE: c_int = 0x3021;
const EGL_DEPTH_SIZE: c_int = 0x3025;
const EGL_STENCIL_SIZE: c_int = 0x3026;
const EGL_RENDERABLE_TYPE: c_int = 0x3040;
const EGL_OPENGL_BIT: c_int = 0x0008;
const EGL_OPENGL_ES2_BIT: c_int = 0x0004;
const EGL_OPENGL_API: c_uint = 0x30A2;
const EGL_OPENGL_ES_API: c_uint = 0x30A0;
const EGL_WIDTH: c_int = 0x3057;
const EGL_HEIGHT: c_int = 0x3056;
const EGL_CONTEXT_MAJOR_VERSION: c_int = 0x3098;
const EGL_CONTEXT_MINOR_VERSION: c_int = 0x30FB;

const GL_FRAMEBUFFER: c_uint = 0x8D40;
const GL_RENDERBUFFER: c_uint = 0x8D41;
const GL_COLOR_ATTACHMENT0: c_uint = 0x8CE0;
const GL_DEPTH_ATTACHMENT: c_uint = 0x8D00;
const GL_DEPTH_STENCIL_ATTACHMENT: c_uint = 0x821A;
const GL_DEPTH24_STENCIL8: c_uint = 0x88F0;
const GL_DEPTH_COMPONENT16: c_uint = 0x81A5;
const GL_TEXTURE_2D: c_uint = 0x0DE1;
const GL_RGBA: c_uint = 0x1908;
const GL_UNSIGNED_BYTE: c_uint = 0x1401;
const GL_TEXTURE_MIN_FILTER: c_uint = 0x2801;
const GL_TEXTURE_MAG_FILTER: c_uint = 0x2800;
const GL_NEAREST: c_int = 0x2600;

type EglGetDisplayFn = unsafe extern "C" fn(*mut c_void) -> EglDisplay;
type EglInitializeFn = unsafe extern "C" fn(EglDisplay, *mut c_int, *mut c_int) -> c_uint;
type EglBindApiFn = unsafe extern "C" fn(c_uint) -> c_uint;
type EglChooseConfigFn =
    unsafe extern "C" fn(EglDisplay, *const c_int, *mut EglConfig, c_int, *mut c_int) -> c_uint;
type EglCreatePbufferSurfaceFn =
    unsafe extern "C" fn(EglDisplay, EglConfig, *const c_int) -> EglSurface;
type EglCreateContextFn =
    unsafe extern "C" fn(EglDisplay, EglConfig, EglContext, *const c_int) -> EglContext;
type EglMakeCurrentFn =
    unsafe extern "C" fn(EglDisplay, EglSurface, EglSurface, EglContext) -> c_uint;
type EglGetProcAddressFn =
    unsafe extern "C" fn(*const c_char) -> Option<retro_proc_address_t>;
type EglDestroyContextFn = unsafe extern "C" fn(EglDisplay, EglContext) -> c_uint;
type EglDestroySurfaceFn = unsafe extern "C" fn(EglDisplay, EglSurface) -> c_uint;
type EglTerminateFn = unsafe extern "C" fn(EglDisplay) -> c_uint;

type GlGenFramebuffersFn = unsafe extern "C" fn(c_int, *mut c_uint);
type GlDeleteFramebuffersFn = unsafe extern "C" fn(c_int, *const c_uint);
type GlBindFramebufferFn = unsafe extern "C" fn(c_uint, c_uint);
type GlGenTexturesFn = unsafe extern "C" fn(c_int, *mut c_uint);
type GlDeleteTexturesFn = unsafe extern "C" fn(c_int, *const c_uint);
type GlBindTextureFn = unsafe extern "C" fn(c_uint, c_uint);
type GlTexImage2DFn = unsafe extern "C" fn(
    c_uint,
    c_int,
    c_int,
    c_int,
    c_int,
    c_int,
    c_uint,
    c_uint,
    *const c_void,
);
type GlTexParameteriFn = unsafe extern "C" fn(c_uint, c_uint, c_int);
type GlFramebufferTexture2DFn = unsafe extern "C" fn(c_uint, c_uint, c_uint, c_uint, c_int);
type GlGenRenderbuffersFn = unsafe extern "C" fn(c_int, *mut c_uint);
type GlDeleteRenderbuffersFn = unsafe extern "C" fn(c_int, *const c_uint);
type GlBindRenderbufferFn = unsafe extern "C" fn(c_uint, c_uint);
type GlRenderbufferStorageFn = unsafe extern "C" fn(c_uint, c_uint, c_int, c_int);
type GlFramebufferRenderbufferFn = unsafe extern "C" fn(c_uint, c_uint, c_uint, c_uint);
type GlReadPixelsFn =
    unsafe extern "C" fn(c_int, c_int, c_int, c_int, c_uint, c_uint, *mut c_void);

struct GlobalHwHandles {
    fbo: usize,
    get_proc: Option<EglGetProcAddressFn>,
}

static HW_HANDLES: OnceLock<Mutex<GlobalHwHandles>> = OnceLock::new();

fn hw_handles() -> &'static Mutex<GlobalHwHandles> {
    HW_HANDLES.get_or_init(|| {
        Mutex::new(GlobalHwHandles {
            fbo: 0,
            get_proc: None,
        })
    })
}

pub unsafe extern "C" fn cb_get_current_framebuffer() -> usize {
    hw_handles().lock().map(|h| h.fbo).unwrap_or(0)
}

pub unsafe extern "C" fn cb_get_proc_address(
    sym: *const c_char,
) -> Option<retro_proc_address_t> {
    if sym.is_null() {
        return None;
    }
    let get_proc = hw_handles().lock().ok().and_then(|h| h.get_proc)?;
    // SAFETY: `get_proc` is `eglGetProcAddress` from the loaded `libEGL.so.1`.
    unsafe { get_proc(sym) }
}

/// Safe RAII offscreen EGL + OpenGL FBO context for hardware-rendered libretro cores.
pub struct HwRenderContext {
    display: EglDisplay,
    surface: EglSurface,
    context: EglContext,
    fbo: c_uint,
    color_tex: c_uint,
    depth_rb: c_uint,
    fbo_w: u32,
    fbo_h: u32,
    pub bottom_left_origin: bool,
    depth: bool,
    stencil: bool,
    context_reset: Option<retro_hw_context_reset_t>,
    context_destroy: Option<retro_hw_context_reset_t>,
    // Resolved EGL/GL function pointers
    egl_make_current: EglMakeCurrentFn,
    egl_destroy_context: EglDestroyContextFn,
    egl_destroy_surface: EglDestroySurfaceFn,
    egl_terminate: EglTerminateFn,
    gl_bind_framebuffer: GlBindFramebufferFn,
    gl_delete_framebuffers: GlDeleteFramebuffersFn,
    gl_bind_texture: GlBindTextureFn,
    gl_tex_image_2d: GlTexImage2DFn,
    gl_delete_textures: GlDeleteTexturesFn,
    gl_bind_renderbuffer: GlBindRenderbufferFn,
    gl_renderbuffer_storage: GlRenderbufferStorageFn,
    gl_delete_renderbuffers: GlDeleteRenderbuffersFn,
    gl_read_pixels: GlReadPixelsFn,
    readback_rgba: Vec<u8>,
    _gl_lib: Library,
    _egl_lib: Library,
}

// SAFETY: Only accessed from the single main emulation thread.
unsafe impl Send for HwRenderContext {}

impl HwRenderContext {
    pub fn create(req: &retro_hw_render_callback) -> Option<Self> {
        let is_gles = matches!(
            req.context_type,
            RETRO_HW_CONTEXT_OPENGLES2
                | RETRO_HW_CONTEXT_OPENGLES3
                | RETRO_HW_CONTEXT_OPENGLES_VERSION
        );
        let is_gl = matches!(
            req.context_type,
            RETRO_HW_CONTEXT_OPENGL | RETRO_HW_CONTEXT_OPENGL_CORE
        );
        if !is_gl && !is_gles {
            return None;
        }

        // SAFETY: Dynamically loading standard Linux EGL and OpenGL/GLES libraries.
        let egl_lib = unsafe { Library::new("libEGL.so.1") }.ok()?;
        let gl_lib = if is_gles {
            unsafe { Library::new("libGLESv2.so.2") }
                .or_else(|_| unsafe { Library::new("libGL.so.1") })
                .ok()?
        } else {
            unsafe { Library::new("libGL.so.1") }.ok()?
        };

        unsafe {
            let egl_get_display: EglGetDisplayFn = *egl_lib.get(b"eglGetDisplay\0").ok()?;
            let egl_initialize: EglInitializeFn = *egl_lib.get(b"eglInitialize\0").ok()?;
            let egl_bind_api: EglBindApiFn = *egl_lib.get(b"eglBindAPI\0").ok()?;
            let egl_choose_config: EglChooseConfigFn = *egl_lib.get(b"eglChooseConfig\0").ok()?;
            let egl_create_pbuffer: EglCreatePbufferSurfaceFn =
                *egl_lib.get(b"eglCreatePbufferSurface\0").ok()?;
            let egl_create_context: EglCreateContextFn =
                *egl_lib.get(b"eglCreateContext\0").ok()?;
            let egl_make_current: EglMakeCurrentFn = *egl_lib.get(b"eglMakeCurrent\0").ok()?;
            let egl_get_proc: EglGetProcAddressFn =
                *egl_lib.get(b"eglGetProcAddress\0").ok()?;
            let egl_destroy_context: EglDestroyContextFn =
                *egl_lib.get(b"eglDestroyContext\0").ok()?;
            let egl_destroy_surface: EglDestroySurfaceFn =
                *egl_lib.get(b"eglDestroySurface\0").ok()?;
            let egl_terminate: EglTerminateFn = *egl_lib.get(b"eglTerminate\0").ok()?;

            let display = egl_get_display(EGL_DEFAULT_DISPLAY);
            if display == EGL_NO_DISPLAY {
                return None;
            }
            let mut major = 0;
            let mut minor = 0;
            if egl_initialize(display, &mut major, &mut minor) == 0 {
                return None;
            }
            let api = if is_gles { EGL_OPENGL_ES_API } else { EGL_OPENGL_API };
            if egl_bind_api(api) == 0 {
                egl_terminate(display);
                return None;
            }

            let cfg_attribs = [
                EGL_SURFACE_TYPE,
                EGL_PBUFFER_BIT,
                EGL_RED_SIZE,
                8,
                EGL_GREEN_SIZE,
                8,
                EGL_BLUE_SIZE,
                8,
                EGL_ALPHA_SIZE,
                8,
                EGL_DEPTH_SIZE,
                if req.depth { 24 } else { 0 },
                EGL_STENCIL_SIZE,
                if req.stencil { 8 } else { 0 },
                EGL_RENDERABLE_TYPE,
                if is_gles {
                    EGL_OPENGL_ES2_BIT
                } else {
                    EGL_OPENGL_BIT
                },
                EGL_NONE,
            ];
            let mut config: EglConfig = std::ptr::null_mut();
            let mut num_cfg: c_int = 0;
            if egl_choose_config(display, cfg_attribs.as_ptr(), &mut config, 1, &mut num_cfg) == 0
                || num_cfg == 0
            {
                egl_terminate(display);
                return None;
            }

            let pbuf_attribs = [EGL_WIDTH, 16, EGL_HEIGHT, 16, EGL_NONE];
            let surface = egl_create_pbuffer(display, config, pbuf_attribs.as_ptr());
            if surface == EGL_NO_SURFACE {
                egl_terminate(display);
                return None;
            }

            let ctx_attribs: Vec<c_int> = if is_gles {
                vec![
                    EGL_CONTEXT_MAJOR_VERSION,
                    req.version_major.max(2) as c_int,
                    EGL_NONE,
                ]
            } else if req.version_major >= 3 {
                vec![
                    EGL_CONTEXT_MAJOR_VERSION,
                    req.version_major as c_int,
                    EGL_CONTEXT_MINOR_VERSION,
                    req.version_minor as c_int,
                    EGL_NONE,
                ]
            } else {
                vec![EGL_NONE]
            };

            let context = egl_create_context(display, config, EGL_NO_CONTEXT, ctx_attribs.as_ptr());
            if context == EGL_NO_CONTEXT {
                egl_destroy_surface(display, surface);
                egl_terminate(display);
                return None;
            }

            if egl_make_current(display, surface, surface, context) == 0 {
                egl_destroy_context(display, context);
                egl_destroy_surface(display, surface);
                egl_terminate(display);
                return None;
            }

            // Resolve GL FBO functions via eglGetProcAddress (fallback to gl_lib)
            macro_rules! load_gl {
                ($name:literal, $ty:ty) => {{
                    if let Some(p) = egl_get_proc($name.as_ptr() as *const c_char) {
                        std::mem::transmute::<retro_proc_address_t, $ty>(p)
                    } else {
                        let s: Symbol<$ty> = gl_lib.get($name).ok()?;
                        *s
                    }
                }};
            }

            let gl_gen_framebuffers = load_gl!(b"glGenFramebuffers\0", GlGenFramebuffersFn);
            let gl_delete_framebuffers =
                load_gl!(b"glDeleteFramebuffers\0", GlDeleteFramebuffersFn);
            let gl_bind_framebuffer = load_gl!(b"glBindFramebuffer\0", GlBindFramebufferFn);
            let gl_gen_textures = load_gl!(b"glGenTextures\0", GlGenTexturesFn);
            let gl_delete_textures = load_gl!(b"glDeleteTextures\0", GlDeleteTexturesFn);
            let gl_bind_texture = load_gl!(b"glBindTexture\0", GlBindTextureFn);
            let gl_tex_image_2d = load_gl!(b"glTexImage2D\0", GlTexImage2DFn);
            let gl_tex_parameteri = load_gl!(b"glTexParameteri\0", GlTexParameteriFn);
            let gl_framebuffer_texture_2d =
                load_gl!(b"glFramebufferTexture2D\0", GlFramebufferTexture2DFn);
            let gl_gen_renderbuffers = load_gl!(b"glGenRenderbuffers\0", GlGenRenderbuffersFn);
            let gl_delete_renderbuffers =
                load_gl!(b"glDeleteRenderbuffers\0", GlDeleteRenderbuffersFn);
            let gl_bind_renderbuffer = load_gl!(b"glBindRenderbuffer\0", GlBindRenderbufferFn);
            let gl_renderbuffer_storage =
                load_gl!(b"glRenderbufferStorage\0", GlRenderbufferStorageFn);
            let gl_framebuffer_renderbuffer =
                load_gl!(b"glFramebufferRenderbuffer\0", GlFramebufferRenderbufferFn);
            let gl_read_pixels = load_gl!(b"glReadPixels\0", GlReadPixelsFn);

            let init_w = 640u32;
            let init_h = 480u32;

            let mut fbo: c_uint = 0;
            gl_gen_framebuffers(1, &mut fbo);
            gl_bind_framebuffer(GL_FRAMEBUFFER, fbo);

            let mut color_tex: c_uint = 0;
            gl_gen_textures(1, &mut color_tex);
            gl_bind_texture(GL_TEXTURE_2D, color_tex);
            gl_tex_image_2d(
                GL_TEXTURE_2D,
                0,
                GL_RGBA as c_int,
                init_w as c_int,
                init_h as c_int,
                0,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                std::ptr::null(),
            );
            gl_tex_parameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
            gl_tex_parameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
            gl_framebuffer_texture_2d(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, color_tex, 0);

            let mut depth_rb: c_uint = 0;
            if req.depth || req.stencil {
                gl_gen_renderbuffers(1, &mut depth_rb);
                gl_bind_renderbuffer(GL_RENDERBUFFER, depth_rb);
                let fmt = if req.stencil {
                    GL_DEPTH24_STENCIL8
                } else {
                    GL_DEPTH_COMPONENT16
                };
                gl_renderbuffer_storage(GL_RENDERBUFFER, fmt, init_w as c_int, init_h as c_int);
                let att = if req.stencil {
                    GL_DEPTH_STENCIL_ATTACHMENT
                } else {
                    GL_DEPTH_ATTACHMENT
                };
                gl_framebuffer_renderbuffer(GL_FRAMEBUFFER, att, GL_RENDERBUFFER, depth_rb);
            }

            if let Ok(mut h) = hw_handles().lock() {
                h.fbo = fbo as usize;
                h.get_proc = Some(egl_get_proc);
            }

            Some(Self {
                display,
                surface,
                context,
                fbo,
                color_tex,
                depth_rb,
                fbo_w: init_w,
                fbo_h: init_h,
                bottom_left_origin: req.bottom_left_origin,
                depth: req.depth,
                stencil: req.stencil,
                context_reset: req.context_reset,
                context_destroy: req.context_destroy,
                egl_make_current,
                egl_destroy_context,
                egl_destroy_surface,
                egl_terminate,
                gl_bind_framebuffer,
                gl_delete_framebuffers,
                gl_bind_texture,
                gl_tex_image_2d,
                gl_delete_textures,
                gl_bind_renderbuffer,
                gl_renderbuffer_storage,
                gl_delete_renderbuffers,
                gl_read_pixels,
                readback_rgba: Vec::new(),
                _gl_lib: gl_lib,
                _egl_lib: egl_lib,
            })
        }
    }

    pub fn make_current(&self) {
        unsafe {
            (self.egl_make_current)(self.display, self.surface, self.surface, self.context);
            (self.gl_bind_framebuffer)(GL_FRAMEBUFFER, self.fbo);
        }
    }

    pub fn resize_fbo(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 || (w <= self.fbo_w && h <= self.fbo_h) {
            return;
        }
        let nw = w.max(self.fbo_w);
        let nh = h.max(self.fbo_h);
        self.make_current();
        unsafe {
            (self.gl_bind_texture)(GL_TEXTURE_2D, self.color_tex);
            (self.gl_tex_image_2d)(
                GL_TEXTURE_2D,
                0,
                GL_RGBA as c_int,
                nw as c_int,
                nh as c_int,
                0,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                std::ptr::null(),
            );
            if self.depth_rb != 0 && (self.depth || self.stencil) {
                (self.gl_bind_renderbuffer)(GL_RENDERBUFFER, self.depth_rb);
                let fmt = if self.stencil {
                    GL_DEPTH24_STENCIL8
                } else {
                    GL_DEPTH_COMPONENT16
                };
                (self.gl_renderbuffer_storage)(GL_RENDERBUFFER, fmt, nw as c_int, nh as c_int);
            }
        }
        self.fbo_w = nw;
        self.fbo_h = nh;
    }

    pub fn context_reset_fn(&self) -> Option<retro_hw_context_reset_t> {
        self.context_reset
    }

    pub fn take_context_destroy_fn(&mut self) -> Option<retro_hw_context_reset_t> {
        self.context_destroy.take()
    }

    /// Read back the FBO into `out_xrgb` (`0x00RRGGBB`), flipping vertically if `bottom_left_origin`.
    pub fn read_pixels_into(&mut self, w: usize, h: usize, out_xrgb: &mut Vec<u32>) {
        if w == 0 || h == 0 {
            return;
        }
        self.resize_fbo(w as u32, h as u32);
        self.make_current();
        self.readback_rgba.resize(w * h * 4, 0);
        unsafe {
            (self.gl_read_pixels)(
                0,
                0,
                w as c_int,
                h as c_int,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                self.readback_rgba.as_mut_ptr() as *mut c_void,
            );
        }
        out_xrgb.resize(w * h, 0);
        for y in 0..h {
            let src_y = if self.bottom_left_origin { h - 1 - y } else { y };
            let src_row = &self.readback_rgba[src_y * w * 4..(src_y + 1) * w * 4];
            let dst_row = &mut out_xrgb[y * w..(y + 1) * w];
            for (dst, px) in dst_row.iter_mut().zip(src_row.chunks_exact(4)) {
                *dst = ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32);
            }
        }
    }
}

impl Drop for HwRenderContext {
    fn drop(&mut self) {
        self.make_current();
        if let Some(f) = self.context_destroy {
            unsafe { f() };
        }
        if let Ok(mut h) = hw_handles().lock() {
            h.fbo = 0;
            h.get_proc = None;
        }
        unsafe {
            if self.depth_rb != 0 {
                (self.gl_delete_renderbuffers)(1, &self.depth_rb);
            }
            if self.color_tex != 0 {
                (self.gl_delete_textures)(1, &self.color_tex);
            }
            if self.fbo != 0 {
                (self.gl_delete_framebuffers)(1, &self.fbo);
            }
            (self.egl_make_current)(self.display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
            (self.egl_destroy_context)(self.display, self.context);
            (self.egl_destroy_surface)(self.display, self.surface);
            (self.egl_terminate)(self.display);
        }
    }
}
