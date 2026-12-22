use crate::config::{AppConfig, CatPalette};
use crate::menu::ContextMenu;
use crate::simulation::{CatState, ParticleKind, Simulation};
use crate::sprites::{
    cat_frame, recolor_pixel, resolve_accessory_char, Rgba, SpriteFrame, CAT_W, HEART_SPRITE,
    SANTA_HAT,
};

/// Software pixel buffer in premultiplied BGRA order (native for both Win32 DIB and X11 32-bit ARGB).
pub struct FrameBuffer {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl FrameBuffer {
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            data: vec![0; (w as usize) * (h as usize) * 4],
        }
    }

    pub fn resize_and_clear(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        let needed = (w as usize) * (h as usize) * 4;
        if self.width != w || self.height != h || self.data.len() != needed {
            self.width = w;
            self.height = h;
            self.data.resize(needed, 0);
        }
        self.data.fill(0);
    }

    #[inline]
    pub fn blend_pixel(&mut self, x: i32, y: i32, color: Rgba) {
        if color.3 == 0 || x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        let sa = color.3 as u32;
        if sa == 255 {
            self.data[idx] = color.2;
            self.data[idx + 1] = color.1;
            self.data[idx + 2] = color.0;
            self.data[idx + 3] = 255;
            return;
        }
        let sr = (color.0 as u32 * sa + 127) / 255;
        let sg = (color.1 as u32 * sa + 127) / 255;
        let sb = (color.2 as u32 * sa + 127) / 255;
        let inv_sa = 255 - sa;

        let db = self.data[idx] as u32;
        let dg = self.data[idx + 1] as u32;
        let dr = self.data[idx + 2] as u32;
        let da = self.data[idx + 3] as u32;

        self.data[idx] = (sb + (db * inv_sa + 127) / 255).min(255) as u8;
        self.data[idx + 1] = (sg + (dg * inv_sa + 127) / 255).min(255) as u8;
        self.data[idx + 2] = (sr + (dr * inv_sa + 127) / 255).min(255) as u8;
        self.data[idx + 3] = (sa + (da * inv_sa + 127) / 255).min(255) as u8;
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgba) {
        if color.3 == 0 || w <= 0 || h <= 0 {
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.width as i32);
        let y1 = (y + h).min(self.height as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend_pixel(px, py, color);
            }
        }
    }

    pub fn draw_rect_outline(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgba) {
        self.fill_rect(x, y, w, 1, color);
        self.fill_rect(x, y + h - 1, w, 1, color);
        self.fill_rect(x, y, 1, h, color);
        self.fill_rect(x + w - 1, y, 1, h, color);
    }

    pub fn draw_logical_pixel(&mut self, lx: i32, ly: i32, scale: i32, color: Rgba) {
        self.fill_rect(lx * scale, ly * scale, scale, scale, color);
    }

    pub fn draw_sprite_frame(
        &mut self,
        frame: &SpriteFrame,
        origin_lx: i32,
        origin_ly: i32,
        scale: i32,
        flip_x: bool,
        palette: CatPalette,
    ) {
        for ry in 0..frame.height {
            for rx in 0..frame.width {
                let raw = frame.pixels[ry * frame.width + rx];
                if raw.3 == 0 {
                    continue;
                }
                let c = recolor_pixel(raw, palette, rx, ry);
                let draw_rx = if flip_x { frame.width - 1 - rx } else { rx };
                self.draw_logical_pixel(
                    origin_lx + draw_rx as i32,
                    origin_ly + ry as i32,
                    scale,
                    c,
                );
            }
        }
    }

    pub fn draw_accessory(
        &mut self,
        rows: &[&str],
        origin_lx: i32,
        origin_ly: i32,
        scale: i32,
        flip_x: bool,
        alpha_mul: f32,
    ) {
        let a_mul = alpha_mul.clamp(0.0, 1.0);
        for (ry, row) in rows.iter().enumerate() {
            let bytes = row.as_bytes();
            let w = bytes.len();
            for (rx, &ch) in bytes.iter().enumerate() {
                let mut c = resolve_accessory_char(ch);
                if c.3 == 0 {
                    continue;
                }
                c.3 = ((c.3 as f32) * a_mul).round() as u8;
                let draw_rx = if flip_x { w - 1 - rx } else { rx };
                self.draw_logical_pixel(
                    origin_lx + draw_rx as i32,
                    origin_ly + ry as i32,
                    scale,
                    c,
                );
            }
        }
    }

    pub fn draw_text(&mut self, x: i32, y: i32, text: &str, color: Rgba) {
        let mut cx = x;
        for ch in text.chars() {
            let glyph = glyph_5x7(ch);
            for (row_idx, &bits) in glyph.iter().enumerate() {
                for col_idx in 0..5 {
                    if (bits >> (4 - col_idx)) & 1 != 0 {
                        self.blend_pixel(cx + col_idx, y + row_idx as i32, color);
                    }
                }
            }
            cx += 6;
        }
    }
}

/// Renders only the crisp pixel-art cat, carried snow mound, floating particles, and context menu.
/// Used as the foreground sprite layer composited by the wgpu WGSL shader.
pub fn render_sprites_and_ui(
    fb: &mut FrameBuffer,
    sim: &Simulation,
    cfg: &AppConfig,
    menu: &ContextMenu,
) {
    let s = cfg.scale.max(1) as i32;
    let px_w = (sim.overlay_w_logical as u32) * (s as u32);
    let px_h = (sim.overlay_h_logical as u32) * (s as u32);
    fb.resize_and_clear(px_w, px_h);
    draw_sprites_and_ui_onto(fb, sim, cfg, menu);
}

/// Full CPU fallback renderer (used only if no wgpu GPU adapter is available).
pub fn render_scene(
    fb: &mut FrameBuffer,
    sim: &Simulation,
    cfg: &AppConfig,
    menu: &ContextMenu,
) {
    let s = cfg.scale.max(1) as i32;
    let px_w = (sim.overlay_w_logical as u32) * (s as u32);
    let px_h = (sim.overlay_h_logical as u32) * (s as u32);
    fb.resize_and_clear(px_w, px_h);

    let surface_y = sim.surface_y_logical.round() as i32;
    let win_left = sim.win_left_logical.round() as i32;

    for f in &sim.snowflakes {
        let lx = f.x.round() as i32;
        let ly = f.y.round() as i32;
        let sz = f.size as i32;
        let color = if sz == 2 {
            Rgba(245, 250, 255, 235)
        } else {
            Rgba(235, 246, 255, 200)
        };
        fb.fill_rect(lx * s, ly * s, sz * s, sz * s, color);
    }

    let snow_top = Rgba(252, 254, 255, 250);
    let snow_mid = Rgba(226, 240, 252, 245);
    let snow_base = Rgba(190, 214, 236, 235);
    for (i, &h_f) in sim.snow_columns.iter().enumerate() {
        let h = h_f.round() as i32;
        if h <= 0 {
            continue;
        }
        let lx = win_left + i as i32;
        for dy in 0..h {
            let ly = surface_y - 1 - dy;
            let color = if dy == h - 1 {
                snow_top
            } else if dy == 0 && h >= 2 {
                snow_base
            } else {
                snow_mid
            };
            fb.draw_logical_pixel(lx, ly, s, color);
        }
    }

    for p in &sim.falling_snow {
        let alpha = (p.alpha.clamp(0.0, 1.0) * 245.0).round() as u8;
        let color = Rgba(242, 249, 255, alpha);
        let lx = p.x.round() as i32;
        let ly = p.y.round() as i32;
        let sz = p.size as i32;
        fb.fill_rect(lx * s, ly * s, sz * s, sz * s, color);
    }

    draw_sprites_and_ui_onto(fb, sim, cfg, menu);
}

fn draw_sprites_and_ui_onto(
    fb: &mut FrameBuffer,
    sim: &Simulation,
    cfg: &AppConfig,
    menu: &ContextMenu,
) {
    let s = cfg.scale.max(1) as i32;
    let surface_y = sim.surface_y_logical.round() as i32;
    let snow_top = Rgba(252, 254, 255, 250);
    let snow_mid = Rgba(226, 240, 252, 245);

    // Growing shaded rolling snowball in front of cat's paws while pushing (caps at MAX_SNOWBALL)
    if matches!(sim.state, CatState::PushingSnow { .. }) && sim.carried_snow > 0.4 {
        let dir = if sim.facing_right { 1 } else { -1 };
        let ratio = (sim.carried_snow / crate::simulation::MAX_SNOWBALL).clamp(0.0, 1.0);
        let radius = (2.0 + ratio * 6.0).round() as i32; // grows from r=2 up to r=8 (16px diameter)
        let ball_cx = sim.cat_x.round() as i32 + dir * (16 + radius);
        let ball_cy = surface_y - radius;
        let snow_outline = Rgba(148, 178, 210, 235);
        let snow_shadow = Rgba(196, 220, 244, 248);
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let dist_sq = dx * dx + dy * dy;
                let r_sq = radius * radius;
                if dist_sq <= r_sq {
                    let is_edge = dist_sq >= (radius - 1).max(0) * (radius - 1).max(0) && radius >= 3;
                    let c = if is_edge {
                        snow_outline
                    } else if dx + dy < -radius / 3 {
                        snow_top
                    } else if dy > radius / 3 {
                        snow_shadow
                    } else {
                        snow_mid
                    };
                    fb.draw_logical_pixel(ball_cx + dx, ball_cy + dy, s, c);
                }
            }
        }
    }

    // PixelLab 48x48 Cat aligned flush onto surface_y via exact frame.bottom_y
    let pose = sim.current_pose();
    let (frame, (hat_ox, hat_oy)) = cat_frame(pose, sim.anim_frame);
    let cat_origin_lx = (sim.cat_x - (CAT_W as f32) * 0.5).round() as i32;
    let cat_origin_ly = sim.cat_y.round() as i32 - (frame.bottom_y as i32);
    let flip_x = !sim.facing_right;

    fb.draw_sprite_frame(frame, cat_origin_lx, cat_origin_ly, s, flip_x, cfg.palette);

    if cfg.santa_hat && pose != crate::sprites::CatPose::Drop {
        let hat_pixel_scale = s * 2;
        let hat_w_log = (SANTA_HAT[0].len() as i32) * 2;
        let draw_hat_x_log = if flip_x {
            cat_origin_lx + (CAT_W as i32) - hat_ox - hat_w_log
        } else {
            cat_origin_lx + hat_ox
        };
        let draw_hat_y_log = cat_origin_ly + hat_oy;
        for (ry, row) in SANTA_HAT.iter().enumerate() {
            let bytes = row.as_bytes();
            let w = bytes.len();
            for (rx, &ch) in bytes.iter().enumerate() {
                let c = resolve_accessory_char(ch);
                if c.3 == 0 {
                    continue;
                }
                let draw_rx = if flip_x { w - 1 - rx } else { rx } as i32;
                fb.fill_rect(
                    draw_hat_x_log * s + draw_rx * hat_pixel_scale,
                    draw_hat_y_log * s + (ry as i32) * hat_pixel_scale,
                    hat_pixel_scale,
                    hat_pixel_scale,
                    c,
                );
            }
        }
    }

    // Floating particles (Hearts, Zzz, Sparkles)
    for p in &sim.particles {
        let fade = 1.0 - (p.life / p.max_life).clamp(0.0, 1.0);
        let lx = p.x.round() as i32;
        let ly = p.y.round() as i32;
        match p.kind {
            ParticleKind::Heart => {
                fb.draw_accessory(&HEART_SPRITE, lx - 3, ly - 3, s * 2, false, fade);
            }
            ParticleKind::Zzz => {
                let a = (fade * 230.0).round() as u8;
                let c = Rgba(210, 232, 255, a);
                let z = s * 2;
                let px = lx * s;
                let py = ly * s;
                fb.fill_rect(px, py, z * 3, z, c);
                fb.fill_rect(px + z, py + z, z, z, c);
                fb.fill_rect(px, py + z * 2, z * 3, z, c);
            }
            ParticleKind::Sparkle => {
                let a = (fade * 255.0).round() as u8;
                let c = Rgba(255, 234, 128, a);
                fb.draw_logical_pixel(lx, ly, s, c);
                fb.draw_logical_pixel(lx - 1, ly, s, Rgba(255, 255, 255, a / 2));
                fb.draw_logical_pixel(lx + 1, ly, s, Rgba(255, 255, 255, a / 2));
                fb.draw_logical_pixel(lx, ly - 1, s, Rgba(255, 255, 255, a / 2));
                fb.draw_logical_pixel(lx, ly + 1, s, Rgba(255, 255, 255, a / 2));
            }
        }
    }

    // In-overlay pixel-art right-click context menu
    if let Some(bounds) = menu.bounds() {
        fb.fill_rect(bounds.x, bounds.y, bounds.w, bounds.h, Rgba(24, 28, 42, 240));
        fb.draw_rect_outline(
            bounds.x,
            bounds.y,
            bounds.w,
            bounds.h,
            Rgba(158, 198, 238, 255),
        );
        fb.draw_rect_outline(
            bounds.x + 1,
            bounds.y + 1,
            bounds.w - 2,
            bounds.h - 2,
            Rgba(52, 62, 92, 255),
        );

        for (idx, item) in menu.items.iter().enumerate() {
            let iy = bounds.y + ContextMenu::PADDING + (idx as i32) * ContextMenu::ITEM_H;
            let is_hovered = menu.hovered == Some(idx);
            if is_hovered {
                fb.fill_rect(
                    bounds.x + 3,
                    iy,
                    bounds.w - 6,
                    ContextMenu::ITEM_H - 1,
                    Rgba(62, 96, 148, 245),
                );
            }
            let text_color = if is_hovered {
                Rgba(255, 255, 255, 255)
            } else {
                Rgba(226, 236, 248, 255)
            };
            fb.draw_text(bounds.x + 8, iy + 5, &item.label, text_color);
        }
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    let c = match ch {
        'ç' | 'Ç' => 'c',
        'ğ' | 'Ğ' => 'g',
        'ı' | 'İ' => 'i',
        'ö' | 'Ö' => 'o',
        'ş' | 'Ş' => 's',
        'ü' | 'Ü' => 'u',
        other => other,
    };
    match c.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        _ => [0; 7],
    }
}
