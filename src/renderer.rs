use crate::config::{AppConfig, CatPalette};
use crate::menu::ContextMenu;
use crate::simulation::{CatState, ParticleKind, Simulation};
use crate::sprites::{
    cat_frame, recolor_pixel, resolve_accessory_char, Rgba, SpriteFrame, CAT_W, HEART_SPRITE,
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

    pub fn draw_sprite_frame(
        &mut self,
        frame: &SpriteFrame,
        origin_x: i32,
        origin_y: i32,
        flip_x: bool,
        palette: CatPalette,
        clip_max_y: Option<i32>,
    ) {
        for ry in 0..frame.height {
            let py = origin_y + ry as i32;
            if let Some(max_y) = clip_max_y {
                if py >= max_y {
                    continue;
                }
            }
            for rx in 0..frame.width {
                let raw = frame.pixels[ry * frame.width + rx];
                if raw.3 == 0 {
                    continue;
                }
                let c = recolor_pixel(raw, palette, rx, ry);
                let draw_rx = if flip_x { frame.width - 1 - rx } else { rx };
                self.blend_pixel(origin_x + draw_rx as i32, py, c);
            }
        }
    }

    pub fn draw_accessory(
        &mut self,
        rows: &[&str],
        origin_x: i32,
        origin_y: i32,
        scale: i32,
        alpha_mul: f32,
    ) {
        let a_mul = alpha_mul.clamp(0.0, 1.0);
        for (ry, row) in rows.iter().enumerate() {
            for (rx, &ch) in row.as_bytes().iter().enumerate() {
                let mut c = resolve_accessory_char(ch);
                if c.3 == 0 {
                    continue;
                }
                c.3 = ((c.3 as f32) * a_mul).round() as u8;
                self.fill_rect(
                    origin_x + (rx as i32) * scale,
                    origin_y + (ry as i32) * scale,
                    scale,
                    scale,
                    c,
                );
            }
        }
    }

    pub fn draw_snowball(&mut self, cx: f32, cy: f32, radius: f32, angle: f32, alpha: f32) {
        let r = radius.round() as i32;
        if r < 2 || alpha <= 0.02 {
            return;
        }
        let icx = cx.round() as i32;
        let icy = cy.round() as i32;
        let a_mul = alpha.clamp(0.0, 1.0);

        let scale_a = |rgba: Rgba| -> Rgba {
            Rgba(rgba.0, rgba.1, rgba.2, ((rgba.3 as f32) * a_mul).round() as u8)
        };
        let snow_top = scale_a(Rgba(253, 254, 255, 252));
        let snow_mid = scale_a(Rgba(228, 241, 253, 248));
        let snow_shadow = scale_a(Rgba(192, 216, 242, 245));
        let snow_outline = scale_a(Rgba(136, 168, 202, 235));
        let dimple_col = scale_a(Rgba(174, 204, 234, 230));
        let highlight_col = scale_a(Rgba(255, 255, 255, 255));

        let r_sq = r * r;
        let inner_sq = (r - 1).max(0) * (r - 1).max(0);
        for dy in -r..=r {
            for dx in -r..=r {
                let d2 = dx * dx + dy * dy;
                if d2 <= r_sq {
                    let c = if d2 >= inner_sq && r >= 3 {
                        snow_outline
                    } else if dx + dy < -r / 3 {
                        snow_top
                    } else if dy > r / 3 {
                        snow_shadow
                    } else {
                        snow_mid
                    };
                    self.blend_pixel(icx + dx, icy + dy, c);
                }
            }
        }

        // Rotating texture dimples + snow crest highlight so the snowball visibly rolls!
        if r >= 3 {
            let orbit = (r as f32) * 0.52;
            for k in 0..3 {
                let a = angle + (k as f32) * (std::f32::consts::TAU / 3.0);
                let px = icx + (a.cos() * orbit).round() as i32;
                let py = icy + (a.sin() * orbit).round() as i32;
                let col = if k == 0 { highlight_col } else { dimple_col };
                self.blend_pixel(px, py, col);
                if r >= 6 {
                    self.blend_pixel(px + 1, py, col);
                }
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

/// Renders only the crisp foreground layer (cat, rolling snowballs, particles, context menu)
/// composited on top of the wgpu WGSL snow shader.
pub fn render_sprites_and_ui(
    fb: &mut FrameBuffer,
    sim: &Simulation,
    cfg: &AppConfig,
    menu: &ContextMenu,
) {
    let px_w = sim.overlay_w_logical as u32;
    let px_h = sim.overlay_h_logical as u32;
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
    let px_w = sim.overlay_w_logical as u32;
    let px_h = sim.overlay_h_logical as u32;
    fb.resize_and_clear(px_w, px_h);

    let surface_y = sim.surface_y_logical.round() as i32;
    let win_left = sim.win_left_logical.round() as i32;

    for f in &sim.snowflakes {
        let tf = (f.y / 28.0).clamp(0.0, 1.0);
        let alpha = (tf * tf * 220.0).round() as u8;
        let lx = f.x.round() as i32;
        let ly = f.y.round() as i32;
        let sz = f.size as i32;
        fb.fill_rect(lx, ly, sz, sz, Rgba(242, 249, 255, alpha));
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
            fb.blend_pixel(lx, ly, color);
        }
        let x_f = lx as f32;
        let wave = 0.5 + 0.5 * (x_f * 0.19 + (x_f * 0.065).sin() * 2.2).sin();
        let overhang = ((h_f / 9.0).clamp(0.0, 1.0) * (1.5 + wave * 3.5)).round() as i32;
        for dy in 0..overhang {
            let color = if dy == overhang - 1 {
                snow_base
            } else {
                snow_mid
            };
            fb.blend_pixel(lx, surface_y + dy, color);
        }
    }

    for p in &sim.falling_snow {
        let alpha = (p.alpha.clamp(0.0, 1.0) * 245.0).round() as u8;
        fb.fill_rect(
            p.x.round() as i32,
            p.y.round() as i32,
            p.size as i32,
            p.size as i32,
            Rgba(242, 249, 255, alpha),
        );
    }

    draw_sprites_and_ui_onto(fb, sim, cfg, menu);
}

fn draw_sprites_and_ui_onto(
    fb: &mut FrameBuffer,
    sim: &Simulation,
    cfg: &AppConfig,
    menu: &ContextMenu,
) {
    let surface_y = sim.surface_y_logical.round() as i32;

    // 1. Launched rolling snowballs tumbling off the window edges
    for b in &sim.launched_snowballs {
        fb.draw_snowball(b.x, b.y, b.radius, b.angle, b.alpha);
    }

    // 2. Active growing rolling snowball pushed in front of the cat
    if let Some((bx, by, radius)) = sim.active_snowball() {
        fb.draw_snowball(bx, by, radius, sim.snowball_angle, 1.0);
    }

    // 3. PixelLab 48x48 Cat (clipped at surface_y while climbing up from behind the window!)
    let pose = sim.current_pose();
    let frame = cat_frame(pose, sim.anim_frame);
    let sway = if sim.state == CatState::Held {
        (sim.time * 9.5).sin() * 1.8
    } else {
        0.0
    };
    let cat_origin_x = (sim.cat_x + sway - (CAT_W as f32) * 0.5).round() as i32;
    let cat_origin_y = sim.cat_y.round() as i32 - (frame.bottom_y as i32);
    let flip_x = !sim.facing_right;
    let clip_y = if sim.state == CatState::ClimbingIn {
        Some(surface_y)
    } else {
        None
    };

    fb.draw_sprite_frame(frame, cat_origin_x, cat_origin_y, flip_x, cfg.palette, clip_y);

    // 4. Floating particles (Hearts, Zzz, Sparkles)
    for p in &sim.particles {
        let fade = 1.0 - (p.life / p.max_life).clamp(0.0, 1.0);
        let lx = p.x.round() as i32;
        let ly = p.y.round() as i32;
        match p.kind {
            ParticleKind::Heart => {
                fb.draw_accessory(&HEART_SPRITE, lx - 6, ly - 6, 2, fade);
            }
            ParticleKind::Zzz => {
                let a = (fade * 230.0).round() as u8;
                let c = Rgba(210, 232, 255, a);
                fb.fill_rect(lx, ly, 6, 2, c);
                fb.fill_rect(lx + 2, ly + 2, 2, 2, c);
                fb.fill_rect(lx, ly + 4, 6, 2, c);
            }
            ParticleKind::Sparkle => {
                let a = (fade * 255.0).round() as u8;
                let c = Rgba(255, 234, 128, a);
                fb.blend_pixel(lx, ly, c);
                fb.blend_pixel(lx - 1, ly, Rgba(255, 255, 255, a / 2));
                fb.blend_pixel(lx + 1, ly, Rgba(255, 255, 255, a / 2));
                fb.blend_pixel(lx, ly - 1, Rgba(255, 255, 255, a / 2));
                fb.blend_pixel(lx, ly + 1, Rgba(255, 255, 255, a / 2));
            }
            ParticleKind::Exclamation => {
                let a = (fade * 255.0).round() as u8;
                let outline = Rgba(42, 18, 22, a);
                let fill = Rgba(255, 86, 86, a);
                // Crisp outlined '!' bar + dot
                fb.fill_rect(lx - 2, ly - 1, 4, 8, outline);
                fb.fill_rect(lx - 1, ly, 2, 6, fill);
                fb.fill_rect(lx - 2, ly + 8, 4, 4, outline);
                fb.fill_rect(lx - 1, ly + 9, 2, 2, fill);
            }
        }
    }

    // 5. Crisp compact pixel-art right-click context menu
    if let Some(bounds) = menu.bounds() {
        fb.fill_rect(bounds.x, bounds.y, bounds.w, bounds.h, Rgba(24, 28, 42, 240));
        fb.fill_rect(bounds.x, bounds.y, bounds.w, 1, Rgba(158, 198, 238, 255));
        fb.fill_rect(bounds.x, bounds.y + bounds.h - 1, bounds.w, 1, Rgba(158, 198, 238, 255));
        fb.fill_rect(bounds.x, bounds.y, 1, bounds.h, Rgba(158, 198, 238, 255));
        fb.fill_rect(bounds.x + bounds.w - 1, bounds.y, 1, bounds.h, Rgba(158, 198, 238, 255));
        fb.fill_rect(bounds.x + 1, bounds.y + 1, bounds.w - 2, 1, Rgba(52, 62, 92, 255));
        fb.fill_rect(
            bounds.x + 1,
            bounds.y + bounds.h - 2,
            bounds.w - 2,
            1,
            Rgba(52, 62, 92, 255),
        );
        fb.fill_rect(bounds.x + 1, bounds.y + 1, 1, bounds.h - 2, Rgba(52, 62, 92, 255));
        fb.fill_rect(
            bounds.x + bounds.w - 2,
            bounds.y + 1,
            1,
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
    match ch.to_ascii_uppercase() {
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
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        _ => [0; 7],
    }
}
