use crate::config::{AppConfig, CatPalette};
use crate::menu::ContextMenu;
use crate::simulation::{CatState, ParticleKind, Simulation};
use crate::sprites::{
    cat_frame, recolor_pixel, resolve_accessory_char, Rgba, SpriteFrame, CAT_W, HEART_SPRITE,
};

/// Software pixel buffer in premultiplied BGRA order (native for Win32 DIB, X11 ARGB, and Wayland ARGB8888).
pub struct FrameBuffer {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    dirty_min_x: i32,
    dirty_min_y: i32,
    dirty_max_x: i32,
    dirty_max_y: i32,
    prev_dirty: Option<(i32, i32, i32, i32)>,
}

impl FrameBuffer {
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            data: vec![0; (w as usize) * (h as usize) * 4],
            dirty_min_x: i32::MAX,
            dirty_min_y: i32::MAX,
            dirty_max_x: -1,
            dirty_max_y: -1,
            prev_dirty: None,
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
            self.data.fill(0);
            self.prev_dirty = Some((0, 0, (w as i32) - 1, (h as i32) - 1));
        } else if self.dirty_max_x >= self.dirty_min_x && self.dirty_max_y >= self.dirty_min_y {
            let x0 = self.dirty_min_x.clamp(0, (w as i32) - 1) as usize;
            let y0 = self.dirty_min_y.clamp(0, (h as i32) - 1) as usize;
            let x1 = self.dirty_max_x.clamp(0, (w as i32) - 1) as usize;
            let y1 = self.dirty_max_y.clamp(0, (h as i32) - 1) as usize;
            let stride = (w as usize) * 4;
            let row_bytes = (x1 - x0 + 1) * 4;
            for y in y0..=y1 {
                let start = y * stride + x0 * 4;
                self.data[start..start + row_bytes].fill(0);
            }
            self.prev_dirty = Some((x0 as i32, y0 as i32, x1 as i32, y1 as i32));
        } else {
            self.prev_dirty = None;
        }
        self.dirty_min_x = i32::MAX;
        self.dirty_min_y = i32::MAX;
        self.dirty_max_x = -1;
        self.dirty_max_y = -1;
    }

    #[allow(dead_code)]
    pub fn damage_rect(&self) -> (i32, i32, i32, i32) {
        let mut min_x = self.dirty_min_x;
        let mut min_y = self.dirty_min_y;
        let mut max_x = self.dirty_max_x;
        let mut max_y = self.dirty_max_y;
        if let Some((px0, py0, px1, py1)) = self.prev_dirty {
            min_x = min_x.min(px0);
            min_y = min_y.min(py0);
            max_x = max_x.max(px1);
            max_y = max_y.max(py1);
        }
        if max_x < min_x || max_y < min_y {
            return (0, 0, 0, 0);
        }
        let x0 = min_x.clamp(0, (self.width as i32) - 1);
        let y0 = min_y.clamp(0, (self.height as i32) - 1);
        let x1 = max_x.clamp(0, (self.width as i32) - 1);
        let y1 = max_y.clamp(0, (self.height as i32) - 1);
        (x0, y0, x1 - x0 + 1, y1 - y0 + 1)
    }

    #[inline]
    pub fn blend_pixel(&mut self, x: i32, y: i32, color: Rgba) {
        if color.3 == 0 || x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        if x < self.dirty_min_x {
            self.dirty_min_x = x;
        }
        if x > self.dirty_max_x {
            self.dirty_max_x = x;
        }
        if y < self.dirty_min_y {
            self.dirty_min_y = y;
        }
        if y > self.dirty_max_y {
            self.dirty_max_y = y;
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

    pub fn draw_soft_dot(&mut self, cx: f32, cy: f32, radius: f32, alpha: f32, rgb: (u8, u8, u8)) {
        if alpha <= 0.01 {
            return;
        }
        let r = radius.clamp(0.85, 2.4);
        let ext = (r * 1.35).ceil() as i32;
        let ix = cx.round() as i32;
        let iy = cy.round() as i32;
        let inner = r * 0.42;
        let outer = r * 1.25;
        let inner_sq = inner * inner;
        let outer_sq = outer * outer;
        let alpha_255 = alpha * 255.0;
        let y_min = (iy - ext).max(0);
        let y_max = (iy + ext).min(self.height as i32 - 1);
        let x_min = (ix - ext).max(0);
        let x_max = (ix + ext).min(self.width as i32 - 1);
        for py in y_min..=y_max {
            let dy = (py as f32 + 0.5) - cy;
            let dy2 = dy * dy;
            if dy2 >= outer_sq {
                continue;
            }
            for px in x_min..=x_max {
                let dx = (px as f32 + 0.5) - cx;
                let d2 = dx * dx + dy2;
                if d2 < outer_sq {
                    let core = if d2 <= inner_sq {
                        1.0
                    } else {
                        1.0 - smoothstep(inner, outer, d2.sqrt())
                    };
                    let a = (core * alpha_255).round() as u8;
                    if a > 2 {
                        self.blend_pixel(px, py, Rgba(rgb.0, rgb.1, rgb.2, a));
                    }
                }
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

        // Rotating texture dimples + highlight so the snowball visibly rolls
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

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn hash21(px: f32, py: f32) -> f32 {
    let mut qx = (px * 123.34).fract();
    let mut qy = (py * 456.21).fract();
    if qx < 0.0 {
        qx += 1.0;
    }
    if qy < 0.0 {
        qy += 1.0;
    }
    let d = qx * (qx + 45.32) + qy * (qy + 45.32);
    qx += d;
    qy += d;
    let r = (qx * qy).fract();
    if r < 0.0 { r + 1.0 } else { r }
}

#[inline]
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Fast cell-iterated port of `tiny_snow_layer` from the WGSL shader.
/// Stamps only active grid cells (~60-100 per layer) with identical fade, wind, and twinkle.
fn draw_atmospheric_snow_layer(
    fb: &mut FrameBuffer,
    sim: &Simulation,
    cell_size: f32,
    speed: f32,
    seed: f32,
    max_r: f32,
    brightness: f32,
) {
    let win_left = sim.win_left_logical;
    let win_right = win_left + sim.win_width_logical as f32;
    let surface_y = sim.surface_y_logical;
    let time = sim.time;

    let cy_min = ((-time * speed) / cell_size).floor() as i32 - 1;
    let cy_max = ((surface_y - time * speed) / cell_size).ceil() as i32 + 1;
    let cx_min = ((win_left - cell_size) / cell_size).floor() as i32;
    let cx_max = ((win_right + cell_size) / cell_size).ceil() as i32;

    for cy in cy_min..=cy_max {
        let cell_y = cy as f32;
        for cx in cx_min..=cx_max {
            let cell_x = cx as f32;
            let h = hash21(cell_x + seed, cell_y + seed);
            if h > 0.18 {
                continue;
            }
            let ox = (hash21(cell_x + seed + 13.7, cell_y + seed + 13.7) - 0.5) * cell_size * 0.65;
            let oy = (hash21(cell_x + seed + 29.3, cell_y + seed + 29.3) - 0.5) * cell_size * 0.65;

            let py = (cell_y + 0.5) * cell_size + oy + time * speed;
            if py < 0.0 || py >= surface_y {
                continue;
            }
            let wind = (time * 0.9 + py * 0.02 + seed).sin() * (cell_size * 0.22);
            let px = (cell_x + 0.5) * cell_size + ox - wind;
            if px < win_left || px > win_right {
                continue;
            }

            let col = ((px - win_left).floor() as usize).min(sim.snow_columns.len().saturating_sub(1));
            let snow_top = surface_y - sim.snow_columns.get(col).copied().unwrap_or(0.0);
            if py >= snow_top {
                continue;
            }

            let tf = smoothstep(0.0, 28.0, py);
            let top_fade = tf * tf;
            let edge_fade = smoothstep(0.0, 22.0, px - win_left)
                * smoothstep(0.0, 22.0, win_right - px);
            let twinkle = 0.78 + 0.22 * (time * 4.0 + h * 40.0).sin();
            let alpha = (top_fade * edge_fade * twinkle * brightness).clamp(0.0, 0.95);
            if alpha <= 0.01 {
                continue;
            }
            let r = mix(0.85, max_r, hash21(cell_x + seed + 7.1, cell_y + seed + 7.1));
            fb.draw_soft_dot(px, py, r, alpha, (242, 250, 255));
        }
    }
}

/// Full CPU renderer preserving every visual effect from the WGSL shader at ultra-low RAM (~10-15 MB).
pub fn render_scene(
    fb: &mut FrameBuffer,
    sim: &Simulation,
    cfg: &AppConfig,
    menu: &ContextMenu,
) {
    let px_w = sim.overlay_w_logical as u32;
    let px_h = sim.overlay_h_logical as u32;
    fb.resize_and_clear(px_w, px_h);

    let win_left = sim.win_left_logical;
    let win_right = win_left + sim.win_width_logical as f32;
    let surface_y = sim.surface_y_logical;
    let time = sim.time;

    // 1. Multi-layer atmospheric snowfall with smooth 28px top fade-in & 22px edge fade
    draw_atmospheric_snow_layer(fb, sim, 22.0, 20.0, 1.3, 1.25, 0.55);
    draw_atmospheric_snow_layer(fb, sim, 32.0, 34.0, 9.7, 1.95, 0.90);

    // 2. Frosted snowbank with scalloped overhang, top halo, subsurface gradient, sparkles & lip shadow
    let num_cols = sim.snow_columns.len();
    for i in 0..num_cols {
        let snow_h = sim.snow_columns[i];
        if snow_h <= 0.4 {
            continue;
        }
        let lx = win_left as i32 + i as i32;
        let x_f = lx as f32 + 0.5;
        let edge_taper =
            smoothstep(0.0, 4.0, x_f - win_left) * smoothstep(0.0, 4.0, win_right - x_f);
        if edge_taper <= 0.01 {
            continue;
        }

        let wave = 0.5 + 0.5 * (x_f * 0.19 + (x_f * 0.065).sin() * 2.2).sin();
        let drip = 0.5 + 0.5 * (x_f * 0.48 + 1.3).sin();
        let overhang = (snow_h / 9.0).clamp(0.0, 1.0) * (1.8 + wave * 3.0 + drip.powi(3) * 2.8);
        let snow_top_y = surface_y - snow_h;
        let snow_bottom_y = surface_y + overhang;
        let total_h = (snow_h + overhang).max(1.0);

        let y_start = (snow_top_y - 2.0).floor() as i32;
        let y_end = (snow_bottom_y + 1.5).ceil() as i32;

        for py in y_start..=y_end {
            let y_f = py as f32 + 0.5;
            let dist_below_top = y_f - snow_top_y;
            if dist_below_top < 0.0 {
                let halo = smoothstep(-2.0, 0.0, dist_below_top) * 0.16 * edge_taper;
                let a = (halo * 255.0).round() as u8;
                if a > 1 {
                    fb.blend_pixel(lx, py, Rgba(214, 240, 255, a));
                }
            } else if y_f <= snow_bottom_y + 1.2 {
                let bottom_aa = 1.0 - smoothstep(snow_bottom_y - 0.8, snow_bottom_y + 0.6, y_f);
                let top_aa = smoothstep(0.0, 1.0, dist_below_top + 0.7);
                let alpha = top_aa * bottom_aa * 0.96 * edge_taper;

                if alpha > 0.01 {
                    let depth = (dist_below_top / total_h).clamp(0.0, 1.0);
                    let t1 = smoothstep(0.05, 0.52, depth);
                    let t2 = smoothstep(0.52, 1.0, depth);
                    let mut r = mix(mix(0.99, 0.89, t1), 0.74, t2);
                    let mut g = mix(mix(0.996, 0.95, t1), 0.85, t2);
                    let mut b = mix(mix(1.0, 0.995, t1), 0.96, t2);

                    if y_f > surface_y {
                        let drop_t = ((y_f - surface_y) / overhang.max(0.5)).clamp(0.0, 1.0);
                        r = mix(r, 0.78, drop_t * 0.45);
                        g = mix(g, 0.89, drop_t * 0.45);
                        b = mix(b, 0.98, drop_t * 0.45);
                    }

                    let rim = 1.0 - smoothstep(0.0, 1.8, dist_below_top);
                    r += 0.07 * rim;
                    g += 0.08 * rim;
                    b += 0.09 * rim;

                    if y_f <= surface_y + 1.0 {
                        let scx = (lx / 2) as f32;
                        let scy = (py / 2) as f32;
                        let sh = hash21(scx + 51.2, scy + 51.2);
                        if sh > 0.94 {
                            let tw = (time * 5.0 + sh * 80.0).sin().max(0.0).powi(6);
                            r += 0.35 * tw;
                            g += 0.45 * tw;
                            b += 0.55 * tw;
                        }
                    }

                    fb.blend_pixel(
                        lx,
                        py,
                        Rgba(
                            (r.clamp(0.0, 1.0) * 255.0).round() as u8,
                            (g.clamp(0.0, 1.0) * 255.0).round() as u8,
                            (b.clamp(0.0, 1.0) * 255.0).round() as u8,
                            (alpha * 255.0).round() as u8,
                        ),
                    );
                } else if y_f > snow_bottom_y && y_f <= snow_bottom_y + 1.2 {
                    let sh_a =
                        (1.0 - smoothstep(snow_bottom_y, snow_bottom_y + 1.2, y_f)) * 0.22 * edge_taper;
                    let a = (sh_a * 255.0).round() as u8;
                    if a > 1 {
                        fb.blend_pixel(lx, py, Rgba(46, 66, 97, a));
                    }
                }
            }
        }
    }

    // 3. Soft anti-aliased physics snowflakes (with smooth 28px top fade-in) & pushed snow spray
    for f in &sim.snowflakes {
        let tf = (f.y / 28.0).clamp(0.0, 1.0);
        let smooth_a = tf * tf * 0.85;
        if smooth_a > 0.01 {
            fb.draw_soft_dot(f.x, f.y, (f.size as f32) * 0.85, smooth_a, (245, 252, 255));
        }
    }
    for p in &sim.falling_snow {
        if p.alpha > 0.02 {
            fb.draw_soft_dot(p.x, p.y, p.size as f32, p.alpha, (245, 252, 255));
        }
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

    // 1. Launched rolling snowballs & shattered mini-chunks
    for b in &sim.launched_snowballs {
        fb.draw_snowball(b.x, b.y, b.radius, b.angle, b.alpha);
    }

    // 2. Active growing rolling snowball pushed in front of the cat
    if let Some((bx, by, radius)) = sim.active_snowball() {
        fb.draw_snowball(bx, by, radius, sim.snowball_angle, 1.0);
    }

    // 3. PixelLab 48x48 Cat (clipped at surface_y while climbing up from behind the window)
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

    // 4. Floating particles (Hearts, Zzz, Sparkles, Exclamation)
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
