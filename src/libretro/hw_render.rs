//! Cross-platform `RETRO_ENVIRONMENT_SET_HW_RENDER` bridge backed by `crate::gpu::GpuRenderer`.

use super::sys::*;
use std::ffi::c_char;

#[derive(Debug, Clone, Copy)]
pub struct HwRenderRequest {
    pub depth: bool,
    pub stencil: bool,
    pub bottom_left_origin: bool,
    pub context_reset: Option<retro_hw_context_reset_t>,
    pub context_destroy: Option<retro_hw_context_reset_t>,
}

pub unsafe extern "C" fn cb_get_current_framebuffer() -> usize {
    crate::gpu::active_hw_fbo_id()
}

pub unsafe extern "C" fn cb_get_proc_address(
    sym: *const c_char,
) -> Option<retro_proc_address_t> {
    let ptr = crate::gpu::resolve_gl_proc(sym);
    if ptr.is_null() {
        None
    } else {
        // SAFETY: `ptr` is a valid OpenGL function pointer returned by `glutin`'s `get_proc_address`.
        Some(unsafe { std::mem::transmute::<*const std::ffi::c_void, retro_proc_address_t>(ptr) })
    }
}

pub fn accept_hw_render(req: &mut retro_hw_render_callback) -> Option<HwRenderRequest> {
    let is_gles = crate::gpu::active_context_is_gles();
    let supported = if is_gles {
        matches!(
            req.context_type,
            RETRO_HW_CONTEXT_OPENGLES2
                | RETRO_HW_CONTEXT_OPENGLES3
                | RETRO_HW_CONTEXT_OPENGLES_VERSION
        )
    } else {
        matches!(
            req.context_type,
            RETRO_HW_CONTEXT_OPENGL | RETRO_HW_CONTEXT_OPENGL_CORE
        )
    };
    if !supported {
        return None;
    }
    req.get_current_framebuffer = Some(cb_get_current_framebuffer);
    req.get_proc_address = Some(cb_get_proc_address);
    Some(HwRenderRequest {
        depth: req.depth,
        stencil: req.stencil,
        bottom_left_origin: req.bottom_left_origin,
        context_reset: req.context_reset,
        context_destroy: req.context_destroy,
    })
}
