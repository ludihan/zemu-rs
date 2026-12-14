use super::App;
use crate::downloader::DownloadStatus;
use crate::video;
use std::time::{Duration, Instant};
use winit::event_loop::ActiveEventLoop;

impl App {
    pub(super) fn step_and_render(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(win) = self.window.as_ref() {
            let sz = win.inner_size();
            self.sync_gui_resolution(sz.width, sz.height);
        }

        if let DownloadStatus::Completed { core_name, path } = self.downloader.status() {
            if self.last_dl_completed.as_ref() != Some(&path) {
                self.last_dl_completed = Some(path.clone());
                self.show_osd(format!("DOWNLOADED CORE: {}", core_name));
            }
        }

        // Poll incoming netplay peer when hosting
        if self.netplay.is_active() && !self.netplay.is_connected() {
            let init_state = self
                .core
                .as_ref()
                .filter(|c| c.game_loaded)
                .and_then(|c| c.serialize_state_bytes());
            if let Some(msg) = self.netplay.poll_incoming(init_state.as_deref()) {
                self.show_osd(msg);
            }
        }
        self.gui.netplay_status = self.netplay.status_label();
        self.gui.netplay_active = self.netplay.is_active();

        let game_active = !self.gui.visible
            && self.core.as_ref().is_some_and(|c| c.game_loaded)
            && (self.focused || !self.cfg.speed.pause_on_focus_loss);

        if game_active && self.rewinding && self.cfg.speed.rewind_enabled {
            if let Some(state_bytes) = self.rewind.pop() {
                if let Some(cr) = self.core.as_mut() {
                    if cr.unserialize_state_bytes(&state_bytes) {
                        let snap = self
                            .input
                            .take_frame_snapshot(&self.cfg.keys, self.gamepads.snapshot());
                        let _ = cr.run_frame(snap, true);
                        let (w, h) = cr.copy_frame(&mut self.game_buf);
                        if w > 0 && h > 0 {
                            self.game_w = w;
                            self.game_h = h;
                        }
                    }
                }
            }
        } else if game_active && (!self.paused || self.step_one_frame) {
            self.step_one_frame = false;
            let netplay_live = self.netplay.is_connected();
            let steps = if self.fast_forward && !netplay_live {
                self.cfg.speed.fast_forward_multiplier.clamp(2, 8)
            } else {
                1
            };
            let mut snap = self
                .input
                .take_frame_snapshot(&self.cfg.keys, self.gamepads.snapshot());
            if netplay_live {
                match self.netplay.sync_inputs(snap.joypad[0]) {
                    Ok((p1, p2)) => {
                        snap.joypad[0] = p1;
                        snap.joypad[1] = p2;
                    }
                    Err(e) => self.show_osd(e),
                }
            }
            let mut last_msgs = Vec::new();
            if let Some(gpu) = self.gpu.as_ref() {
                gpu.bind_hw_fbo();
            }
            if let Some(cr) = self.core.as_mut() {
                for step in 0..steps {
                    let frame_inp = if step == 0 {
                        snap.clone()
                    } else {
                        let mut repeated = snap.clone();
                        repeated.mouse_dx = 0;
                        repeated.mouse_dy = 0;
                        repeated
                    };
                    let (audio_samples, msgs) = cr.run_frame(frame_inp, self.fast_forward);
                    if !self.fast_forward {
                        self.audio.push_samples(&audio_samples);
                    }
                    last_msgs.extend(msgs);
                }
                if self.cfg.speed.rewind_enabled && !self.fast_forward && self.rewind.should_capture() {
                    if let Some(bytes) = cr.serialize_state_bytes() {
                        self.rewind.push(bytes);
                    }
                }
                if let Some((hw_w, hw_h, _)) = cr.last_frame_was_hw() {
                    self.game_w = hw_w;
                    self.game_h = hw_h;
                } else {
                    let (w, h) = cr.copy_frame(&mut self.game_buf);
                    if w > 0 && h > 0 {
                        self.game_w = w;
                        self.game_h = h;
                    }
                }
                self.audio.set_input_sample_rate(cr.info.sample_rate);
                if let Some(rumble) = cr.take_rumble_update() {
                    for (port, &(strong, weak)) in rumble.iter().enumerate() {
                        self.gamepads.set_rumble(port, strong, weak);
                    }
                }
                if cr.shutdown_requested() {
                    cr.unload_game();
                    self.gui.visible = true;
                    self.sync_cursor_visibility();
                }
            }
            for m in last_msgs {
                self.show_osd(m);
            }
        }

        // Allow capturing a physical gamepad button when `CONFIG -> INPUT` is in rebind mode
        if self.gui.visible {
            if let Some(target) = self.input.rebinding {
                if let Some(btn) = self.gamepads.poll_pressed_button() {
                    self.gamepads
                        .rebind_button(target.port as usize, btn, target.button);
                    self.input.rebinding = None;
                    self.show_osd(format!(
                        "BOUND PAD P{} {}",
                        target.port + 1,
                        target.button.label()
                    ));
                }
            }
        }

        // Expire old OSD message
        if let Some((_, expiry)) = &self.osd_msg {
            if Instant::now() >= *expiry {
                self.osd_msg = None;
            }
        }

        self.fps_counter += 1;
        let fps_elapsed = self.fps_timer.elapsed();
        if fps_elapsed >= Duration::from_millis(500) {
            self.current_fps = (self.fps_counter as f32) / fps_elapsed.as_secs_f32();
            self.fps_counter = 0;
            self.fps_timer = Instant::now();
        }

        let gw_gui = self.gui_w;
        let gh_gui = self.gui_h;
        let actions = if self.gui.visible {
            let has_game = self.core.as_ref().is_some_and(|c| c.game_loaded);
            let backdrop = if has_game {
                video::resample_to(
                    &self.game_buf,
                    self.game_w as usize,
                    self.game_h as usize,
                    &mut self.backdrop_buf,
                    gw_gui,
                    gh_gui,
                );
                Some(self.backdrop_buf.as_slice())
            } else {
                None
            };
            self.gui.render_and_update(
                &mut self.gui_buf,
                gw_gui,
                gh_gui,
                backdrop,
                &mut self.cfg,
                &mut self.core,
                &mut self.input,
                &self.downloader,
            )
        } else {
            Vec::new()
        };

        if !actions.is_empty() {
            self.handle_gui_actions(actions, event_loop);
        }

        let osd_text = self.osd_msg.as_ref().map(|(s, _)| s.clone());
        let fps_opt = if self.cfg.video.show_fps && !self.gui.visible {
            Some(self.current_fps)
        } else {
            None
        };

        let Some(win) = self.window.as_ref() else {
            return;
        };
        let size = win.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        gpu.resize(size.width, size.height);

        if self.gui.visible {
            if osd_text.is_some() {
                video::draw_osd(&mut self.gui_buf, gw_gui, gh_gui, osd_text.as_deref(), None);
            }
            let vp = video::compute_viewport(
                size.width as usize,
                size.height as usize,
                gw_gui,
                gh_gui,
                self.cfg.video.aspect_ratio,
                true,
            );
            gpu.present_xrgb(
                size.width as usize,
                size.height as usize,
                &self.gui_buf,
                gw_gui,
                gh_gui,
                vp,
                self.cfg.video.filter,
                false,
            );
        } else if let Some((hw_w, hw_h, bottom_left)) =
            self.core.as_ref().and_then(|c| c.last_frame_was_hw())
        {
            let vp = video::compute_viewport(
                size.width as usize,
                size.height as usize,
                hw_w as usize,
                hw_h as usize,
                self.cfg.video.aspect_ratio,
                false,
            );
            gpu.present_hw_fbo(
                size.width as usize,
                size.height as usize,
                hw_w as usize,
                hw_h as usize,
                vp,
                self.cfg.video.filter,
                bottom_left,
            );
        } else {
            let gw = self.game_w as usize;
            let gh = self.game_h as usize;
            let vp = video::compute_viewport(
                size.width as usize,
                size.height as usize,
                gw,
                gh,
                self.cfg.video.aspect_ratio,
                false,
            );
            if osd_text.is_some() || fps_opt.is_some() {
                let mut tmp = self.game_buf.clone();
                video::draw_osd(&mut tmp, gw, gh, osd_text.as_deref(), fps_opt);
                gpu.present_xrgb(
                    size.width as usize,
                    size.height as usize,
                    &tmp,
                    gw,
                    gh,
                    vp,
                    self.cfg.video.filter,
                    true,
                );
            } else {
                gpu.present_xrgb(
                    size.width as usize,
                    size.height as usize,
                    &self.game_buf,
                    gw,
                    gh,
                    vp,
                    self.cfg.video.filter,
                    true,
                );
            }
        }
    }
}

