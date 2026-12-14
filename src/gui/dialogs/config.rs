use crate::config::{AspectRatio, Config, GuiEffect, VideoFilter};
use crate::gui::canvas::{Canvas, point_in};
use crate::gui::types::GuiAction;
use crate::gui::{GuiState, TextField};
use crate::input::{InputState, JoypadButton, RebindTarget, binding_for, short_key_label};

impl GuiState {
    pub(in crate::gui) fn draw_input_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        interactive: bool,
        cfg: &mut Config,
        input: &mut InputState,
    ) {
        // Classic #1 / #2 / EXT tabs across top of INPUT window
        let tabs = [("#1", 0u8), ("#2", 1u8), ("EXT", 2u8)];
        for (i, (lbl, tid)) in tabs.iter().enumerate() {
            let tx = x + 6 + (i as i32) * 32;
            let ty = y + 14;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, tx, ty, 28, 11);
            c.draw_button(tx, ty, 28, 11, lbl, hov, self.input_tab == *tid);
            if hov && self.mouse_clicked {
                self.input_tab = *tid;
                input.rebinding = None;
            }
        }
        c.divider(x + 6, y + 27, w - 12);

        if self.input_tab == 2 {
            c.draw_text(x + 8, y + 32, "EXTRA BUTTONS (P1):", c.pal.text);
            for (i, btn) in JoypadButton::EXTRA_4.iter().enumerate() {
                let col = (i / 2) as i32;
                let row = (i % 2) as i32;
                let bx = x + 8 + col * 102;
                let by = y + 44 + row * 15;
                c.draw_text(bx, by + 3, btn.label(), c.pal.text);
                let target = RebindTarget {
                    port: 0,
                    button: *btn,
                };
                let key_label = if input.rebinding == Some(target) {
                    "---".into()
                } else {
                    short_key_label(binding_for(&cfg.keys, 0, *btn))
                };
                let kx = bx + 42;
                let hov = interactive && point_in(self.mouse_x, self.mouse_y, kx, by, 52, 11);
                c.fill_rect(kx, by, 52, 11, c.pal.input_bg);
                if hov {
                    c.rect_outline(kx, by, 52, 11, c.pal.list_sel);
                }
                c.draw_text_clipped_flat(kx + 4, by + 3, 7, &key_label, c.pal.text_green);
                if hov && self.mouse_clicked {
                    input.rebinding = Some(target);
                }
            }
            c.draw_text(x + 8, y + 80, "ANALOG L: P1 D-PAD", c.pal.text_dim);
            c.draw_text(x + 8, y + 90, "ANALOG R: NUMPAD 2/4/6/8", c.pal.text_dim);
            c.draw_text(x + 8, y + 100, "KB/MOUSE/GUN/TOUCH: AUTO", c.pal.text_green);
        } else {
            let port = self.input_tab;
            for (i, btn) in JoypadButton::STANDARD_12.iter().enumerate() {
                let col = (i / 6) as i32;
                let row = (i % 6) as i32;
                let bx = x + 8 + col * 102;
                let by = y + 32 + row * 15;
                c.draw_text(bx, by + 3, btn.label(), c.pal.text);
                let target = RebindTarget { port, button: *btn };
                let key_label = if input.rebinding == Some(target) {
                    "---".into()
                } else {
                    short_key_label(binding_for(&cfg.keys, port, *btn))
                };
                let kx = bx + 42;
                let hov = interactive && point_in(self.mouse_x, self.mouse_y, kx, by, 52, 11);
                c.fill_rect(kx, by, 52, 11, c.pal.input_bg);
                if hov {
                    c.rect_outline(kx, by, 52, 11, c.pal.list_sel);
                }
                c.draw_text_clipped_flat(kx + 4, by + 3, 7, &key_label, c.pal.text_green);
                if hov && self.mouse_clicked {
                    input.rebinding = Some(target);
                }
            }
        }

        c.divider(x + 8, y + h - 23, w - 16);
        let def_y = y + h - 18;
        let def_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, def_y, 64, 12);
        c.draw_button(x + 8, def_y, 64, 12, "DEFAULTS", def_hov, false);
        if def_hov && self.mouse_clicked {
            cfg.keys = Default::default();
            input.rebinding = None;
            self.pending_actions.push(GuiAction::SaveConfig);
        }

        // Classic deep-navy floating prompt modal when waiting for key capture
        if let Some(target) = input.rebinding {
            let pw = 148;
            let ph = 38;
            let px = x + (w - pw) / 2;
            let py = y + (h - ph) / 2;
            c.fill_rect(px, py, pw, ph, 0x0000_0048);
            c.rect_outline(px, py, pw, ph, c.pal.win_hi);
            c.draw_text_flat(
                px + 6,
                py + 6,
                &format!("ENTER KEY FOR P{} {}", target.port + 1, target.button.label()),
                c.pal.text,
            );
            c.draw_text_flat(px + 6, py + 16, "OR BUTTON TO USE", c.pal.text);
            c.draw_text_flat(px + 6, py + 26, "(ESC TO CANCEL)", c.pal.text_dim);
        }
    }

    pub(in crate::gui) fn draw_video_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        _h: i32,
        interactive: bool,
        cfg: &mut Config,
    ) {
        c.draw_text(x + 8, y + 19, "WINDOW SCALE:", c.pal.text_dim);
        for (i, sc) in [1u32, 2, 3, 4].iter().enumerate() {
            let bx = x + 8 + (i as i32) * 32;
            let by = y + 28;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, bx, by, 28, 12);
            c.draw_button(bx, by, 28, 12, &format!("{}X", sc), hov, cfg.video.scale == *sc);
            if hov && self.mouse_clicked {
                cfg.video.scale = *sc;
                cfg.video.fullscreen = false;
                self.pending_actions.push(GuiAction::ApplyVideo);
            }
        }

        let fs_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 45, 90, 9);
        c.draw_checkbox(x + 8, y + 45, cfg.video.fullscreen, "FULLSCREEN", fs_hov);
        if fs_hov && self.mouse_clicked {
            cfg.video.fullscreen = !cfg.video.fullscreen;
            self.pending_actions.push(GuiAction::ApplyVideo);
        }

        let fps_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 106, y + 45, 74, 9);
        c.draw_checkbox(x + 106, y + 45, cfg.video.show_fps, "SHOW FPS", fps_hov);
        if fps_hov && self.mouse_clicked {
            cfg.video.show_fps = !cfg.video.show_fps;
            self.pending_actions.push(GuiAction::SaveConfig);
        }

        c.divider(x + 8, y + 57, w - 16);
        c.draw_text(x + 8, y + 62, "ASPECT RATIO:", c.pal.text_dim);
        let aspects = [
            AspectRatio::FourThree,
            AspectRatio::EightSeven,
            AspectRatio::SixteenNine,
            AspectRatio::Stretch,
        ];
        for (i, ar) in aspects.iter().enumerate() {
            let bx = x + 8 + (i as i32) * 48;
            let by = y + 71;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, bx, by, 45, 12);
            c.draw_button(bx, by, 45, 12, ar.name(), hov, cfg.video.aspect_ratio == *ar);
            if hov && self.mouse_clicked {
                cfg.video.aspect_ratio = *ar;
                self.pending_actions.push(GuiAction::ApplyVideo);
            }
        }

        c.divider(x + 8, y + 87, w - 16);
        c.draw_text(x + 8, y + 92, "VIDEO FILTER:", c.pal.text_dim);
        let filters = [
            VideoFilter::None,
            VideoFilter::Scanlines25,
            VideoFilter::Scanlines50,
            VideoFilter::Scanlines100,
            VideoFilter::Interpolation,
            VideoFilter::Scale2x,
            VideoFilter::SuperEagle,
            VideoFilter::CrtPhosphor,
            VideoFilter::Greyscale,
        ];
        for (i, flt) in filters.iter().enumerate() {
            let col = (i / 5) as i32;
            let row = (i % 5) as i32;
            let bx = x + 8 + col * 100;
            let by = y + 102 + row * 12;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, bx, by, 96, 9);
            c.draw_checkbox(bx, by, cfg.video.filter == *flt, flt.name(), hov);
            if hov && self.mouse_clicked {
                cfg.video.filter = *flt;
                self.pending_actions.push(GuiAction::SaveConfig);
            }
        }
    }

    pub(in crate::gui) fn draw_sound_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        _h: i32,
        interactive: bool,
        cfg: &mut Config,
    ) {
        let en_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 20, 100, 9);
        c.draw_checkbox(x + 8, y + 20, cfg.sound.enabled, "ENABLE SOUND", en_hov);
        if en_hov && self.mouse_clicked {
            cfg.sound.enabled = !cfg.sound.enabled;
            self.pending_actions.push(GuiAction::ApplyAudio);
        }

        c.divider(x + 8, y + 33, w - 16);
        let vol_txt = format!("VOLUME: {}%", cfg.sound.volume);
        c.draw_text(x + 8, y + 39, &vol_txt, c.pal.text);
        let sx = x + 8;
        let sy = y + 50;
        let sw = w - 16;
        c.draw_slider(sx, sy, sw, cfg.sound.volume as u32, 100, c.pal.text_green);
        if interactive
            && self.mouse_down
            && point_in(self.mouse_x, self.mouse_y, sx - 2, sy - 2, sw + 4, 12)
        {
            let rel = ((self.mouse_x - sx).clamp(0, sw) * 100) / sw.max(1);
            cfg.sound.volume = rel as u8;
            self.pending_actions.push(GuiAction::ApplyAudio);
        }
    }

    pub(in crate::gui) fn draw_speed_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        _h: i32,
        interactive: bool,
        cfg: &mut Config,
    ) {
        let th_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 20, 130, 9);
        c.draw_checkbox(x + 8, y + 20, cfg.speed.throttle, "AUTO FRAME RATE", th_hov);
        if th_hov && self.mouse_clicked {
            cfg.speed.throttle = !cfg.speed.throttle;
            self.pending_actions.push(GuiAction::SaveConfig);
        }

        c.divider(x + 8, y + 33, w - 16);
        c.draw_text(x + 8, y + 39, "FAST FORWARD SPEED:", c.pal.text_dim);
        for (i, mult) in [2u32, 4, 8].iter().enumerate() {
            let bx = x + 8 + (i as i32) * 38;
            let by = y + 50;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, bx, by, 32, 12);
            c.draw_button(
                bx,
                by,
                32,
                12,
                &format!("{}X", mult),
                hov,
                cfg.speed.fast_forward_multiplier == *mult,
            );
            if hov && self.mouse_clicked {
                cfg.speed.fast_forward_multiplier = *mult;
                self.pending_actions.push(GuiAction::SaveConfig);
            }
        }
    }

    pub(in crate::gui) fn draw_options_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        _w: i32,
        _h: i32,
        interactive: bool,
        cfg: &mut Config,
    ) {
        let sram_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 21, 130, 9);
        c.draw_checkbox(x + 8, y + 21, cfg.speed.auto_save_sram, "AUTO-SAVE SRAM", sram_hov);
        if sram_hov && self.mouse_clicked {
            cfg.speed.auto_save_sram = !cfg.speed.auto_save_sram;
            self.pending_actions.push(GuiAction::SaveConfig);
        }

        let pf_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 36, 140, 9);
        c.draw_checkbox(
            x + 8,
            y + 36,
            cfg.speed.pause_on_focus_loss,
            "PAUSE UNFOCUSED",
            pf_hov,
        );
        if pf_hov && self.mouse_clicked {
            cfg.speed.pause_on_focus_loss = !cfg.speed.pause_on_focus_loss;
            self.pending_actions.push(GuiAction::SaveConfig);
        }

        let rw_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 51, 140, 9);
        c.draw_checkbox(x + 8, y + 51, cfg.speed.rewind_enabled, "ENABLE REWIND", rw_hov);
        if rw_hov && self.mouse_clicked {
            cfg.speed.rewind_enabled = !cfg.speed.rewind_enabled;
            self.pending_actions.push(GuiAction::SaveConfig);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::gui) fn draw_paths_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        interactive: bool,
        blink: bool,
        cfg: &mut Config,
    ) {
        let fields = [
            ("ROM DIR:", TextField::PathRom, cfg.paths.rom_dir.clone()),
            ("CORE DIR:", TextField::PathCore, cfg.paths.core_dir.clone()),
            ("SAVE DIR:", TextField::PathSave, cfg.paths.save_dir.clone()),
            ("SYS DIR:", TextField::PathSystem, cfg.paths.system_dir.clone()),
        ];

        for (i, (label, tf, val)) in fields.iter().enumerate() {
            let fy = y + 19 + (i as i32) * 23;
            c.draw_text(x + 8, fy, label, c.pal.text_dim);
            let iy = fy + 8;
            let iw = w - 16;
            if interactive
                && self.mouse_clicked
                && point_in(self.mouse_x, self.mouse_y, x + 8, iy, iw, 11)
            {
                self.focused_field = *tf;
            }
            c.draw_text_input(x + 8, iy, iw, val, self.focused_field == *tf, blink);
        }

        let btn_y = y + h - 18;
        let sv_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, btn_y, 64, 12);
        c.draw_button(x + 8, btn_y, 64, 12, "SAVE CFG", sv_hov, false);
        if sv_hov && self.mouse_clicked {
            cfg.ensure_dirs();
            self.pending_actions.push(GuiAction::SaveConfig);
            self.pending_actions.push(GuiAction::Osd("PATHS SAVED.".into()));
        }
    }

    pub(in crate::gui) fn draw_gui_opt_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        interactive: bool,
        cfg: &mut Config,
    ) {
        c.draw_text(x + 8, y + 18, "BG EFFECT:", c.pal.text_dim);
        let effects = [
            GuiEffect::Snow,
            GuiEffect::Water,
            GuiEffect::Burn,
            GuiEffect::Smoke,
            GuiEffect::None,
        ];
        for (i, fx) in effects.iter().enumerate() {
            let bx = x + 8 + (i as i32) * 39;
            let by = y + 27;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, bx, by, 36, 11);
            c.draw_button(bx, by, 36, 11, fx.name(), hov, cfg.gui.effect == *fx);
            if hov && self.mouse_clicked {
                cfg.gui.effect = *fx;
                self.pending_actions.push(GuiAction::SaveConfig);
            }
        }

        let c1 = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 43, 76, 9);
        let c2 = interactive && point_in(self.mouse_x, self.mouse_y, x + 104, y + 43, 94, 9);
        let c3 = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 55, 92, 9);
        let c4 = interactive && point_in(self.mouse_x, self.mouse_y, x + 104, y + 55, 88, 9);

        c.draw_checkbox(x + 8, y + 43, cfg.gui.shadow, "SHADOW", c1);
        c.draw_checkbox(x + 104, y + 43, cfg.gui.transparent, "TRANSPARENT", c2);
        c.draw_checkbox(x + 8, y + 55, cfg.gui.custom_cursor, "PIXEL CURSOR", c3);
        c.draw_checkbox(x + 104, y + 55, cfg.gui.show_clock, "SHOW CLOCK", c4);

        if c1 && self.mouse_clicked {
            cfg.gui.shadow = !cfg.gui.shadow;
            self.pending_actions.push(GuiAction::SaveConfig);
        }
        if c2 && self.mouse_clicked {
            cfg.gui.transparent = !cfg.gui.transparent;
            self.pending_actions.push(GuiAction::SaveConfig);
        }
        if c3 && self.mouse_clicked {
            cfg.gui.custom_cursor = !cfg.gui.custom_cursor;
            self.pending_actions.push(GuiAction::SaveConfig);
        }
        if c4 && self.mouse_clicked {
            cfg.gui.show_clock = !cfg.gui.show_clock;
            self.pending_actions.push(GuiAction::SaveConfig);
        }

        c.divider(x + 8, y + 67, w - 16);
        // Classic WIN / TITLE / BACK color selector tabs
        let tabs = [("WIN", 0u8), ("TITLE", 1u8), ("BACK", 2u8)];
        for (i, (lbl, tab_id)) in tabs.iter().enumerate() {
            let bx = x + 8 + (i as i32) * 44;
            let by = y + 73;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, bx, by, 40, 11);
            c.draw_button(bx, by, 40, 11, lbl, hov, self.gui_color_tab == *tab_id);
            if hov && self.mouse_clicked {
                self.gui_color_tab = *tab_id;
            }
        }

        let (cur_r, cur_g, cur_b) = match self.gui_color_tab {
            1 => (cfg.gui.title_r, cfg.gui.title_g, cfg.gui.title_b),
            2 => (cfg.gui.bg_r, cfg.gui.bg_g, cfg.gui.bg_b),
            _ => (cfg.gui.win_r, cfg.gui.win_g, cfg.gui.win_b),
        };

        let sw = (w - 48).max(40);
        let sliders = [
            ("R", y + 90, cur_r, 0x00E8_3838),
            ("G", y + 104, cur_g, 0x0038_E848),
            ("B", y + 118, cur_b, 0x0040_78FF),
        ];
        for (idx, (lbl, sy, val, col)) in sliders.iter().enumerate() {
            c.draw_text(x + 8, *sy, lbl, c.pal.text);
            c.draw_slider(x + 18, *sy, sw, *val as u32, 31, *col);
            c.draw_text(x + 22 + sw, *sy, &format!("{:02}", val), c.pal.text_dim);
            if interactive
                && self.mouse_down
                && point_in(self.mouse_x, self.mouse_y, x + 16, *sy - 1, sw + 4, 9)
            {
                let v = (((self.mouse_x - (x + 18)).clamp(0, sw) * 31) / sw.max(1)) as u8;
                match (self.gui_color_tab, idx) {
                    (0, 0) => cfg.gui.win_r = v,
                    (0, 1) => cfg.gui.win_g = v,
                    (0, _) => cfg.gui.win_b = v,
                    (1, 0) => cfg.gui.title_r = v,
                    (1, 1) => cfg.gui.title_g = v,
                    (1, _) => cfg.gui.title_b = v,
                    (_, 0) => cfg.gui.bg_r = v,
                    (_, 1) => cfg.gui.bg_g = v,
                    (_, _) => cfg.gui.bg_b = v,
                }
            }
        }

        let rst_y = y + h - 18;
        let rst_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, rst_y, 60, 12);
        c.draw_button(x + 8, rst_y, 60, 12, "DEFAULTS", rst_hov, false);
        if rst_hov && self.mouse_clicked {
            cfg.gui = Default::default();
            self.pending_actions.push(GuiAction::SaveConfig);
        }
    }

}
