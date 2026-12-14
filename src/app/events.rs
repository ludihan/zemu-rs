use super::App;
use crate::gpu::GpuRenderer;
use crate::gui::WindowKind;
use crate::input::{keycode_to_retrok, modifiers_to_retro};
use crate::video;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
use winit::window::{Window, WindowId};

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let (w, h) = self.window_logical_size();
        let attrs = Window::default_attributes()
            .with_title("zemu")
            .with_inner_size(LogicalSize::new(w, h));
        let (gpu, win) =
            GpuRenderer::new(event_loop, attrs).expect("failed to initialize OpenGL renderer");

        self.window = Some(win);
        self.gpu = Some(gpu);
        self.apply_video_settings();
        self.sync_cursor_visibility();
        self.init_startup_core();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                self.cfg.save();
                self.teardown_core();
                event_loop.exit();
            }
            WindowEvent::Resized(new_size) => {
                self.sync_gui_resolution(new_size.width, new_size.height);
            }
            WindowEvent::Focused(f) => {
                self.focused = f;
                if !f {
                    self.release_core_keys();
                    self.fast_forward = false;
                    self.rewinding = false;
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = m.state();
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(win) = &self.window {
                    let size = win.inner_size();
                    if self.gui.visible {
                        let vp = video::compute_viewport(
                            size.width as usize,
                            size.height as usize,
                            self.gui_w,
                            self.gui_h,
                            self.cfg.video.aspect_ratio,
                            true,
                        );
                        if vp.w > 0 && vp.h > 0 {
                            let gx = ((position.x as i32 - vp.x as i32) * self.gui_w as i32)
                                / vp.w as i32;
                            let gy = ((position.y as i32 - vp.y as i32) * self.gui_h as i32)
                                / vp.h as i32;
                            self.gui.on_mouse_move(gx, gy);
                        }
                    } else {
                        let vp = video::compute_viewport(
                            size.width as usize,
                            size.height as usize,
                            self.game_w as usize,
                            self.game_h as usize,
                            self.cfg.video.aspect_ratio,
                            false,
                        );
                        self.input.on_cursor_moved(
                            position.x,
                            position.y,
                            vp.x,
                            vp.y,
                            vp.w,
                            vp.h,
                        );
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                if self.gui.visible {
                    if button == MouseButton::Left {
                        self.gui.on_mouse_button(pressed);
                    }
                } else {
                    self.input.on_mouse_button(button, pressed);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x, y),
                    MouseScrollDelta::PixelDelta(p) => ((p.x / 16.0) as f32, (p.y / 16.0) as f32),
                };
                if self.gui.visible {
                    self.gui.on_scroll(dy.round() as i32);
                } else {
                    self.input.on_mouse_wheel(dx, dy);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let pressed = event.state == ElementState::Pressed;
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };

                if pressed && self.gui.visible && self.input.rebinding.is_some() {
                    if code == KeyCode::Escape {
                        self.input.rebinding = None;
                    } else if let Some(target) = self.input.apply_rebind(code, &mut self.cfg.keys) {
                        self.cfg.save();
                        self.show_osd(format!("BOUND P{} {}", target.port + 1, target.button.label()));
                    }
                    return;
                }

                if pressed && self.gui.visible && self.input.rebinding.is_none() {
                    match code {
                        KeyCode::ArrowLeft if !self.gui.is_text_input_focused() => {
                            self.gui.on_nav_key(-1, 0, false, &self.cfg, self.core.as_ref(), &self.downloader);
                            return;
                        }
                        KeyCode::ArrowRight if !self.gui.is_text_input_focused() => {
                            self.gui.on_nav_key(1, 0, false, &self.cfg, self.core.as_ref(), &self.downloader);
                            return;
                        }
                        KeyCode::ArrowUp if !self.gui.is_text_input_focused() => {
                            self.gui.on_nav_key(0, -1, false, &self.cfg, self.core.as_ref(), &self.downloader);
                            return;
                        }
                        KeyCode::ArrowDown if !self.gui.is_text_input_focused() => {
                            self.gui.on_nav_key(0, 1, false, &self.cfg, self.core.as_ref(), &self.downloader);
                            return;
                        }
                        KeyCode::Enter if !self.modifiers.alt_key() && !self.gui.is_text_input_focused() => {
                            self.gui.on_nav_key(0, 0, true, &self.cfg, self.core.as_ref(), &self.downloader);
                            return;
                        }
                        _ => {}
                    }
                }

                if pressed && self.gui.visible && self.gui.is_text_input_focused() {
                    if code == KeyCode::Backspace {
                        self.gui.on_backspace(&mut self.cfg);
                        return;
                    }
                    if code == KeyCode::Escape {
                        self.gui.close_top_window();
                        return;
                    }
                    if let Key::Character(ref s) = event.logical_key {
                        for ch in s.chars() {
                            self.gui.on_text_char(ch, &mut self.cfg);
                        }
                        return;
                    }
                    if matches!(event.logical_key, Key::Named(NamedKey::Space)) {
                        self.gui.on_text_char(' ', &mut self.cfg);
                        return;
                    }
                }

                let kb_core = self
                    .core
                    .as_ref()
                    .is_some_and(|c| c.has_keyboard_callback());

                if code == KeyCode::Enter && self.modifiers.alt_key() {
                    if pressed {
                        self.cfg.video.fullscreen = !self.cfg.video.fullscreen;
                        self.apply_video_settings();
                        self.cfg.save();
                    }
                    return;
                }

                // Plain `Esc` toggles the GUI; `Shift+Esc` forwards real `RETROK_ESCAPE` to computer cores.
                if code == KeyCode::Escape && !(kb_core && !self.gui.visible && self.modifiers.shift_key()) {
                    if pressed {
                        if self.gui.visible {
                            if self.gui.open_menu.is_some() {
                                self.gui.open_menu = None;
                            } else if self.gui.has_open_windows() {
                                self.gui.close_top_window();
                            } else if self.core.as_ref().is_some_and(|c| c.game_loaded) {
                                self.gui.visible = false;
                                self.sync_cursor_visibility();
                            }
                        } else {
                            self.release_core_keys();
                            self.sync_hw_game_buf();
                            self.gui.visible = true;
                            self.fast_forward = false;
                            self.rewinding = false;
                            self.audio.clear();
                            self.sync_cursor_visibility();
                        }
                    }
                    return;
                }

                // In keyboard-enabled computer cores (C64, DOSBox, etc.), pass plain F1-F10
                // straight to the core; hold Alt+F2/F3/F4/F7/F8 for frontend hotkeys.
                let fn_hotkey_ok = !kb_core || self.gui.visible || self.modifiers.alt_key();
                match code {
                    KeyCode::F2 if fn_hotkey_ok => {
                        if pressed {
                            let slot = self.gui.state_slot;
                            self.sync_hw_game_buf();
                            if let Some(cr) = self.core.as_ref() {
                                match cr.save_state(slot) {
                                    Ok(()) => {
                                        cr.save_state_thumbnail(
                                            slot,
                                            &self.game_buf,
                                            self.game_w as usize,
                                            self.game_h as usize,
                                        );
                                        self.show_osd(format!("STATE {} SAVED.", slot));
                                    }
                                    Err(e) => self.show_osd(e),
                                }
                            }
                        }
                        return;
                    }
                    KeyCode::F3 if fn_hotkey_ok => {
                        if pressed {
                            self.release_core_keys();
                            self.gui.visible = true;
                            self.gui.open_window(
                                WindowKind::PickState,
                                &self.cfg,
                                self.core.as_ref(),
                                &self.downloader,
                            );
                            self.sync_cursor_visibility();
                        }
                        return;
                    }
                    KeyCode::F4 if fn_hotkey_ok => {
                        if pressed {
                            let slot = self.gui.state_slot;
                            if let Some(cr) = self.core.as_ref() {
                                match cr.load_state(slot) {
                                    Ok(()) => self.show_osd(format!("STATE {} LOADED.", slot)),
                                    Err(e) => self.show_osd(e),
                                }
                            }
                        }
                        return;
                    }
                    KeyCode::F7 if fn_hotkey_ok => {
                        if pressed && !self.gui.visible {
                            self.paused = !self.paused;
                            self.show_osd(if self.paused { "PAUSED." } else { "RESUMED." });
                        }
                        return;
                    }
                    KeyCode::F8 if fn_hotkey_ok => {
                        if pressed && !self.gui.visible {
                            self.paused = true;
                            self.step_one_frame = true;
                        }
                        return;
                    }
                    KeyCode::F12 => {
                        if pressed {
                            self.take_screenshot();
                        }
                        return;
                    }
                    _ => {}
                }

                if code == KeyCode::Tab && (!kb_core || self.modifiers.alt_key() || !pressed) {
                    self.fast_forward = pressed && !self.gui.visible;
                    if !kb_core || self.modifiers.alt_key() {
                        return;
                    }
                }
                if code == KeyCode::Backspace {
                    if !pressed {
                        self.rewinding = false;
                    } else if !self.gui.visible
                        && self.cfg.speed.rewind_enabled
                        && (!kb_core || self.modifiers.alt_key())
                    {
                        self.rewinding = true;
                        self.audio.clear();
                        return;
                    }
                }

                self.input.set_key(code, pressed);

                // Forward keyboard events to cores using RETRO_ENVIRONMENT_SET_KEYBOARD_CALLBACK
                if !self.gui.visible {
                    if let (Some(cr), Some(retrok)) = (self.core.as_ref(), keycode_to_retrok(code)) {
                        let ch_u32 = match &event.logical_key {
                            Key::Character(s) => s.chars().next().map(|c| c as u32).unwrap_or(0),
                            Key::Named(NamedKey::Space) => b' ' as u32,
                            Key::Named(NamedKey::Enter) => b'\r' as u32,
                            Key::Named(NamedKey::Backspace) => 8,
                            Key::Named(NamedKey::Tab) => 9,
                            _ => 0,
                        };
                        cr.send_keyboard_event(
                            pressed,
                            retrok,
                            ch_u32,
                            modifiers_to_retro(self.modifiers),
                        );
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.step_and_render(event_loop);
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let target_fps = if self.gui.visible {
            60.0
        } else {
            self.core
                .as_ref()
                .map(|c| c.info.fps)
                .unwrap_or(60.0)
                .clamp(24.0, 120.0)
        };
        let frame_dur = Duration::from_secs_f64(1.0 / target_fps);
        let now = Instant::now();

        if !self.cfg.speed.throttle || now.duration_since(self.last_frame_time) >= frame_dur {
            self.last_frame_time = now;
            if let Some(win) = &self.window {
                win.request_redraw();
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(now + frame_dur));
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.last_frame_time + frame_dur));
        }
    }
}

