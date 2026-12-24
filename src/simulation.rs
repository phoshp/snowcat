use crate::menu::Rect;
use crate::sprites::{CatPose, CAT_H, CAT_W};

/// Fixed 1x logical pixel metrics for the 48x48 PixelLab cat.
pub const MAX_SNOW_HEIGHT: f32 = 14.0;
pub const MAX_SNOWBALL: f32 = 24.0;
pub const SIDE_MARGIN_LOGICAL: i32 = 28;
pub const TOP_HEIGHT_LOGICAL: i32 = 56;
pub const TITLEBAR_BOTTOM_LOGICAL: i32 = 46;
pub const BOTTOM_DROP_LOGICAL: i32 = 44;
const SNOW_SPAWN_RATE_PER_100PX: f32 = 6.0; // Normal snow intensity
const SNOW_SHED_THRESHOLD: f32 = 10.5;
const SNOW_SHED_INTERVAL: f32 = 0.22;
const MAX_FALLING_SNOW_PARTICLES: usize = 180;

#[derive(Debug, Clone)]
pub struct Snowflake {
    pub x: f32,
    pub y: f32,
    pub vy: f32,
    pub drift_phase: f32,
    pub drift_amp: f32,
    pub size: u8,
}

#[derive(Debug, Clone)]
pub struct FallingSnow {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub size: u8,
    pub alpha: f32,
}

#[derive(Debug, Clone)]
pub struct RollingSnowball {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub radius: f32,
    pub angle: f32,
    pub angular_vel: f32,
    pub alpha: f32,
    /// When `Some(t)`, counts down to 0 and shatters into mini-chunks + snow burst!
    pub shatter_timer: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct FloatingParticle {
    pub x: f32,
    pub y: f32,
    pub vy: f32,
    pub life: f32,
    pub max_life: f32,
    pub kind: ParticleKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticleKind {
    Heart,
    Zzz,
    Sparkle,
    Exclamation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatState {
    ClimbingIn,
    Dropping,
    Idle,
    Sitting,
    Stretching,
    Sleeping,
    WalkingToSnow { target_col: usize, push_dir: i8 },
    PushingSnow { push_dir: i8 },
    Panicking { flee_dir: i8 },
    Happy,
    Held,
}

pub struct Simulation {
    pub win_width_logical: usize,
    pub overlay_w_logical: usize,
    pub overlay_h_logical: usize,
    pub win_left_logical: f32,
    pub surface_y_logical: f32,
    pub is_maximized: bool,

    pub snow_columns: Vec<f32>,
    pub snowflakes: Vec<Snowflake>,
    pub falling_snow: Vec<FallingSnow>,
    pub launched_snowballs: Vec<RollingSnowball>,
    pub particles: Vec<FloatingParticle>,

    pub cat_x: f32,
    pub cat_y: f32,
    pub cat_vy: f32,
    pub facing_right: bool,
    pub state: CatState,
    pub state_timer: f32,
    pub anim_timer: f32,
    pub anim_frame: usize,
    pub carried_snow: f32,
    pub snowball_angle: f32,
    pub time: f32,

    spawn_accum: f32,
    shed_accum: f32,
    zzz_accum: f32,
    pet_count: u8,
    pet_decay_timer: f32,
    pushes_since_nap: u8,
    next_nap_duration: f32,
}

impl Simulation {
    pub fn new(win_w_px: i32, is_maximized: bool) -> Self {
        let mut sim = Self {
            win_width_logical: 1,
            overlay_w_logical: 1,
            overlay_h_logical: 1,
            win_left_logical: 0.0,
            surface_y_logical: 0.0,
            is_maximized,
            snow_columns: Vec::new(),
            snowflakes: Vec::new(),
            falling_snow: Vec::new(),
            launched_snowballs: Vec::new(),
            particles: Vec::new(),
            cat_x: 0.0,
            cat_y: 0.0,
            cat_vy: 0.0,
            facing_right: true,
            state: CatState::ClimbingIn,
            state_timer: 0.0,
            anim_timer: 0.0,
            anim_frame: 0,
            carried_snow: 0.0,
            snowball_angle: 0.0,
            time: 0.0,
            spawn_accum: 0.0,
            shed_accum: 0.0,
            zzz_accum: 0.0,
            pet_count: 0,
            pet_decay_timer: 0.0,
            pushes_since_nap: 0,
            next_nap_duration: 10.0,
        };
        sim.resize_for_window(win_w_px, is_maximized, true);
        sim
    }

    pub fn resize_for_window(
        &mut self,
        win_w_px: i32,
        is_maximized: bool,
        reset_for_new_window: bool,
    ) {
        let win_w_log = win_w_px.max(64) as usize;
        let margin = if is_maximized { 0 } else { SIDE_MARGIN_LOGICAL };
        let top_h = if is_maximized {
            TITLEBAR_BOTTOM_LOGICAL
        } else {
            TOP_HEIGHT_LOGICAL
        };
        let bottom_h = BOTTOM_DROP_LOGICAL;

        self.is_maximized = is_maximized;
        self.win_width_logical = win_w_log;
        self.win_left_logical = margin as f32;
        self.surface_y_logical = top_h as f32;
        self.overlay_w_logical = win_w_log + (margin as usize) * 2;
        self.overlay_h_logical = (top_h + bottom_h) as usize;

        if reset_for_new_window {
            self.snow_columns = vec![0.0; win_w_log];
            self.snowflakes.clear();
            self.falling_snow.clear();
            self.launched_snowballs.clear();
            self.carried_snow = 0.0;
            self.snowball_angle = 0.0;
            // Climb up from behind the top edge of the new window!
            self.cat_x = self.win_left_logical + (win_w_log as f32) * 0.5;
            self.cat_y = self.surface_y_logical + 36.0;
            self.cat_vy = 0.0;
            self.state = CatState::ClimbingIn;
            self.state_timer = 0.0;
        } else if self.snow_columns.len() != win_w_log {
            self.snow_columns.resize(win_w_log, 0.0);
            let min_x = self.win_left_logical + 16.0;
            let max_x = self.win_left_logical + (win_w_log as f32) - 16.0;
            self.cat_x = self.cat_x.clamp(min_x, max_x.max(min_x));
            if !matches!(
                self.state,
                CatState::ClimbingIn | CatState::Dropping | CatState::Held
            ) {
                self.cat_y = self.surface_y_logical;
            }
        }
    }

    pub fn clear_snow(&mut self) {
        for h in &mut self.snow_columns {
            *h = 0.0;
        }
        self.carried_snow = 0.0;
    }

    /// Restores a previously saved snow heightmap for a window, resampling smoothly if resized.
    pub fn restore_snow(&mut self, saved: &[f32]) {
        if saved.is_empty() || self.snow_columns.is_empty() {
            return;
        }
        let dst_len = self.snow_columns.len();
        let src_len = saved.len();
        if dst_len == src_len {
            self.snow_columns.copy_from_slice(saved);
        } else {
            for i in 0..dst_len {
                let src_idx = (i * src_len / dst_len).min(src_len - 1);
                self.snow_columns[i] = saved[src_idx].clamp(0.0, MAX_SNOW_HEIGHT);
            }
        }
    }

    /// Current pushed snowball radius & center position `(x, y, radius)` if actively pushing.
    pub fn active_snowball(&self) -> Option<(f32, f32, f32)> {
        if !matches!(self.state, CatState::PushingSnow { .. }) || self.carried_snow <= 0.4 {
            return None;
        }
        let dir = if self.facing_right { 1.0 } else { -1.0 };
        let ratio = (self.carried_snow / MAX_SNOWBALL).clamp(0.0, 1.0);
        let radius = 2.0 + ratio * 6.0; // r = 2..8 px
        let ball_x = self.cat_x + dir * (16.0 + radius);
        let ball_y = self.surface_y_logical - radius;
        Some((ball_x, ball_y, radius))
    }

    pub fn cat_bounds_px(&self) -> Rect {
        let left = (self.cat_x - (CAT_W as f32) * 0.5).floor() as i32;
        let top = (self.cat_y - (CAT_H as f32)).floor() as i32;
        Rect {
            x: left,
            y: top,
            w: CAT_W as i32,
            h: CAT_H as i32,
        }
    }

    pub fn pet_cat(&mut self) {
        if self.state == CatState::Held || self.state == CatState::ClimbingIn {
            return;
        }
        let dir = if self.facing_right { 1.0 } else { -1.0 };
        let head_x = self.cat_x + dir * 8.0;
        let head_y = self.cat_y - 31.0;

        self.pet_count = self.pet_count.saturating_add(1);
        self.pet_decay_timer = 5.5;
        self.carried_snow = 0.0;

        for _ in 0..3 {
            self.particles.push(FloatingParticle {
                x: head_x + (fastrand::f32() - 0.5) * 10.0,
                y: head_y + (fastrand::f32() - 0.5) * 4.0,
                vy: -14.0 - fastrand::f32() * 7.0,
                life: 0.0,
                max_life: 1.0 + fastrand::f32() * 0.35,
                kind: ParticleKind::Heart,
            });
        }

        // Petting the cat a lot makes it cozy and sleepy!
        if self.pet_count >= 4 {
            self.pet_count = 0;
            self.next_nap_duration = 12.0 + fastrand::f32() * 5.0;
            self.state = CatState::Stretching;
            self.state_timer = 0.9;
            self.anim_frame = 0;
        } else {
            self.state = CatState::Happy;
            self.state_timer = 1.4;
        }
    }

    pub fn trigger_happy_burst(&mut self) {
        self.pet_cat();
        let dir = if self.facing_right { 1.0 } else { -1.0 };
        let head_x = self.cat_x + dir * 8.0;
        let head_y = self.cat_y - 31.0;
        for _ in 0..12 {
            let angle = fastrand::f32() * std::f32::consts::TAU;
            let speed = 16.0 + fastrand::f32() * 24.0;
            self.falling_snow.push(FallingSnow {
                x: self.cat_x,
                y: self.cat_y - 16.0,
                vx: angle.cos() * speed,
                vy: angle.sin() * speed - 20.0,
                size: if fastrand::bool() { 2 } else { 1 },
                alpha: 1.0,
            });
        }
        for _ in 0..4 {
            self.particles.push(FloatingParticle {
                x: head_x + (fastrand::f32() - 0.5) * 14.0,
                y: head_y,
                vy: -18.0 - fastrand::f32() * 10.0,
                life: 0.0,
                max_life: 0.9 + fastrand::f32() * 0.4,
                kind: ParticleKind::Sparkle,
            });
        }
    }

    pub fn trigger_panic(&mut self, flee_dir: i8) {
        if self.state == CatState::Held || self.state == CatState::ClimbingIn {
            return;
        }
        let dir = if flee_dir >= 0 { 1 } else { -1 };
        let already_panicking = matches!(self.state, CatState::Panicking { .. });
        self.facing_right = dir > 0;
        self.carried_snow = 0.0;
        self.state = CatState::Panicking { flee_dir: dir };
        self.state_timer = 0.7 + fastrand::f32() * 0.25;

        if !already_panicking {
            let head_x = self.cat_x + (dir as f32) * 8.0;
            let head_y = self.cat_y - 34.0;
            self.particles.push(FloatingParticle {
                x: head_x,
                y: head_y,
                vy: -12.0,
                life: 0.0,
                max_life: 0.75,
                kind: ParticleKind::Exclamation,
            });
        }
    }

    pub fn begin_drag(&mut self) {
        self.state = CatState::Held;
        self.carried_snow = 0.0;
        self.cat_vy = 0.0;
    }

    pub fn update_drag_local(&mut self, local_x_px: i32, local_y_px: i32) {
        self.cat_x = (local_x_px as f32).clamp(16.0, (self.overlay_w_logical as f32) - 16.0);
        self.cat_y = (local_y_px as f32 + 18.0).clamp(24.0, self.surface_y_logical);
    }

    pub fn end_drag(&mut self) {
        let min_x = self.win_left_logical + 16.0;
        let max_x = self.win_left_logical + (self.win_width_logical as f32) - 16.0;
        self.cat_x = self.cat_x.clamp(min_x, max_x.max(min_x));
        self.state = CatState::Dropping;
        self.cat_vy = 0.0;
    }

    pub fn current_pose(&self) -> CatPose {
        match self.state {
            CatState::ClimbingIn => CatPose::Climb,
            CatState::Dropping => CatPose::Drop,
            CatState::Idle => CatPose::Idle,
            CatState::Sitting => CatPose::Sit,
            CatState::Stretching => CatPose::Stretch,
            CatState::Sleeping => CatPose::Sleep,
            CatState::WalkingToSnow { .. } | CatState::Panicking { .. } => CatPose::Walk,
            CatState::PushingSnow { .. } => CatPose::Push,
            CatState::Happy => CatPose::Happy,
            CatState::Held => CatPose::Held,
        }
    }

    /// Returns `true` when smooth 30 FPS motion is noticeable (cat moving/dragging/panicking
    /// or active snowballs / falling snow bursts). Calm idle/nap states run comfortably at 15 FPS.
    pub fn is_high_activity(&self) -> bool {
        matches!(
            self.state,
            CatState::ClimbingIn
                | CatState::Dropping
                | CatState::WalkingToSnow { .. }
                | CatState::PushingSnow { .. }
                | CatState::Panicking { .. }
                | CatState::Happy
                | CatState::Held
        ) || !self.launched_snowballs.is_empty()
            || !self.falling_snow.is_empty()
    }

    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.001, 0.10);
        self.time += dt;

        let frame_period = match self.state {
            CatState::Panicking { .. } => 0.055,
            CatState::ClimbingIn => 0.12,
            CatState::WalkingToSnow { .. } => 0.095,
            CatState::PushingSnow { .. } => 0.11,
            CatState::Stretching => 0.36,
            CatState::Sleeping => 0.55,
            CatState::Happy => 0.16,
            CatState::Held => 0.18,
            CatState::Dropping => 0.22,
            _ => 0.32,
        };
        self.anim_timer += dt;
        if self.anim_timer >= frame_period {
            self.anim_timer -= frame_period;
            self.anim_frame = self.anim_frame.wrapping_add(1);
        }

        self.update_snowfall(dt);
        self.update_snow_shedding(dt);
        self.update_falling_snow(dt);
        self.update_launched_snowballs(dt);
        self.update_particles(dt);
        self.update_cat(dt);
    }

    fn update_snowfall(&mut self, dt: f32) {
        let rate = SNOW_SPAWN_RATE_PER_100PX * (self.win_width_logical as f32 / 100.0);
        self.spawn_accum += rate.max(0.8) * dt;
        while self.spawn_accum >= 1.0 && self.snowflakes.len() < 160 {
            self.spawn_accum -= 1.0;
            let x = self.win_left_logical
                + 4.0
                + fastrand::f32() * ((self.win_width_logical as f32) - 8.0).max(1.0);
            self.snowflakes.push(Snowflake {
                x,
                y: 0.0,
                vy: 14.0 + fastrand::f32() * 14.0,
                drift_phase: fastrand::f32() * std::f32::consts::TAU,
                drift_amp: 2.5 + fastrand::f32() * 4.0,
                size: if fastrand::u8(0..5) == 0 { 2 } else { 1 },
            });
        }

        let win_left = self.win_left_logical;
        let win_right = win_left + (self.win_width_logical as f32);
        let win_w = self.win_width_logical;
        let surface_y = self.surface_y_logical;
        let time = self.time;

        let mut landed: Vec<(usize, f32)> = Vec::new();
        self.snowflakes.retain_mut(|f| {
            f.y += f.vy * dt;
            f.x = (f.x + (time * 1.8 + f.drift_phase).sin() * f.drift_amp * dt)
                .clamp(win_left + 1.0, (win_right - 1.0).max(win_left + 1.0));

            let col_f = f.x - win_left;
            if col_f >= 0.0 && (col_f as usize) < win_w {
                let col = col_f as usize;
                let pile_top = surface_y - self.snow_columns[col];
                if f.y >= pile_top {
                    let amount = if f.size == 2 { 1.3 } else { 0.8 };
                    landed.push((col, amount));
                    return false;
                }
            }
            f.y < surface_y + 2.0
        });

        for (col, amount) in landed {
            self.deposit_snow(col, amount);
        }
    }

    fn deposit_snow(&mut self, col: usize, amount: f32) {
        let len = self.snow_columns.len();
        if col >= len {
            return;
        }
        let weights = [
            (-3isize, 0.14f32),
            (-2, 0.28),
            (-1, 0.45),
            (0, 0.60),
            (1, 0.45),
            (2, 0.28),
            (3, 0.14),
        ];
        for (off, w) in weights {
            let idx = col as isize + off;
            if idx >= 0 && (idx as usize) < len {
                let i = idx as usize;
                self.snow_columns[i] = (self.snow_columns[i] + amount * w).min(MAX_SNOW_HEIGHT);
            }
        }
        for i in col.saturating_sub(4)..(col + 5).min(len) {
            if i + 1 < len {
                let diff = self.snow_columns[i] - self.snow_columns[i + 1];
                if diff > 1.2 {
                    let transfer = (diff - 1.2) * 0.45;
                    self.snow_columns[i] -= transfer;
                    self.snow_columns[i + 1] += transfer;
                } else if diff < -1.2 {
                    let transfer = (-diff - 1.2) * 0.45;
                    self.snow_columns[i] += transfer;
                    self.snow_columns[i + 1] -= transfer;
                }
            }
        }
    }

    fn update_snow_shedding(&mut self, dt: f32) {
        self.shed_accum += dt;
        if self.shed_accum < SNOW_SHED_INTERVAL {
            return;
        }
        self.shed_accum -= SNOW_SHED_INTERVAL;

        let len = self.snow_columns.len();
        if len < 8 {
            return;
        }

        // Scan in segments so wide windows can shed from multiple heavy piles.
        const SEGMENT_WIDTH: usize = 36;
        let mut shed_peaks: Vec<(usize, f32)> = Vec::new();
        let mut start = 0;
        while start < len {
            let end = (start + SEGMENT_WIDTH).min(len);
            let mut best_col = start;
            let mut best_h = 0.0f32;
            for col in start..end {
                let h = self.snow_columns[col];
                if h > best_h {
                    best_h = h;
                    best_col = col;
                }
            }
            if best_h >= SNOW_SHED_THRESHOLD {
                let excess = ((best_h - SNOW_SHED_THRESHOLD)
                    / (MAX_SNOW_HEIGHT - SNOW_SHED_THRESHOLD).max(0.5))
                .clamp(0.0, 1.0);
                let slump_prob = 0.28 + 0.57 * excess;
                if fastrand::f32() < slump_prob {
                    shed_peaks.push((best_col, best_h));
                }
            }
            start = end;
        }

        let win_left = self.win_left_logical;
        let surface_y = self.surface_y_logical;

        for (peak_col, peak_h) in shed_peaks {
            let radius = 5 + fastrand::usize(0..4); // 5..8 px half-width
            let drop_center = 3.0 + fastrand::f32() * 2.2;
            let r_f = radius as f32;

            for off in -(radius as isize)..=(radius as isize) {
                let idx = peak_col as isize + off;
                if idx >= 0 && (idx as usize) < len {
                    let t = (off.abs() as f32) / (r_f + 1.0);
                    let falloff = (1.0 - t * t).max(0.0);
                    let col = idx as usize;
                    self.snow_columns[col] =
                        (self.snow_columns[col] - drop_center * falloff).max(0.0);
                }
            }

            let count = 4 + fastrand::usize(0..4);
            for _ in 0..count {
                if self.falling_snow.len() >= MAX_FALLING_SNOW_PARTICLES {
                    break;
                }
                let jitter_x = (fastrand::f32() - 0.5) * (r_f * 1.6);
                let spawn_x = (win_left + peak_col as f32 + jitter_x)
                    .clamp(win_left + 1.0, win_left + (len as f32) - 1.0);
                let spawn_y = surface_y - peak_h * (0.25 + fastrand::f32() * 0.55);
                self.falling_snow.push(FallingSnow {
                    x: spawn_x,
                    y: spawn_y,
                    vx: (fastrand::f32() - 0.5) * 18.0,
                    vy: 6.0 + fastrand::f32() * 14.0,
                    size: if fastrand::u8(0..3) == 0 { 2 } else { 1 },
                    alpha: 0.95,
                });
            }
        }
    }

    fn update_falling_snow(&mut self, dt: f32) {
        let max_y = (self.overlay_h_logical as f32) + 2.0;
        let max_x = (self.overlay_w_logical as f32) + 2.0;
        self.falling_snow.retain_mut(|p| {
            p.vy += 88.0 * dt;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.vx *= 0.975;
            if p.y > self.surface_y_logical {
                p.alpha -= dt * 1.5;
            } else {
                p.alpha -= dt * 0.45;
            }
            p.alpha > 0.02 && p.y < max_y && p.x > -2.0 && p.x < max_x
        });
    }

    fn update_launched_snowballs(&mut self, dt: f32) {
        let max_y = (self.overlay_h_logical as f32) + 10.0;
        let max_x = (self.overlay_w_logical as f32) + 10.0;
        let surface_y = self.surface_y_logical;
        let mut trail: Vec<FallingSnow> = Vec::new();
        let mut mini_chunks: Vec<RollingSnowball> = Vec::new();
        let mut burst_sparkles: Vec<FloatingParticle> = Vec::new();

        self.launched_snowballs.retain_mut(|b| {
            b.vy += 125.0 * dt;
            b.x += b.vx * dt;
            b.y += b.vy * dt;
            b.angle += b.angular_vel * dt;
            b.vx *= 0.985;

            if let Some(ref mut t) = b.shatter_timer {
                *t -= dt;
                if *t <= 0.0 {
                    // Shatter into 3-5 mini tumbling snow chunks + lush snow spray + icy sparkles!
                    let n_mini = (3 + ((b.radius / 3.0) as usize)).min(5);
                    for _ in 0..n_mini {
                        let a = fastrand::f32() * std::f32::consts::TAU;
                        let spd = 14.0 + fastrand::f32() * 22.0;
                        mini_chunks.push(RollingSnowball {
                            x: b.x + a.cos() * (b.radius * 0.4),
                            y: b.y + a.sin() * (b.radius * 0.4),
                            vx: b.vx * 0.65 + a.cos() * spd,
                            vy: b.vy * 0.55 + a.sin() * spd - 8.0,
                            radius: (b.radius * (0.32 + fastrand::f32() * 0.18)).clamp(1.8, 3.4),
                            angle: fastrand::f32() * std::f32::consts::TAU,
                            angular_vel: (fastrand::f32() - 0.5) * 18.0,
                            alpha: 0.95,
                            shatter_timer: None,
                        });
                    }
                    let n_flakes = ((b.radius * 4.5).ceil() as usize).clamp(18, 36);
                    for _ in 0..n_flakes {
                        let a = fastrand::f32() * std::f32::consts::TAU;
                        let spd = 12.0 + fastrand::f32() * 32.0;
                        trail.push(FallingSnow {
                            x: b.x + (fastrand::f32() - 0.5) * b.radius * 1.2,
                            y: b.y + (fastrand::f32() - 0.5) * b.radius * 1.2,
                            vx: b.vx * 0.45 + a.cos() * spd,
                            vy: b.vy * 0.45 + a.sin() * spd - 6.0,
                            size: if fastrand::u8(0..2) == 0 { 2 } else { 1 },
                            alpha: 1.0,
                        });
                    }
                    for _ in 0..3 {
                        burst_sparkles.push(FloatingParticle {
                            x: b.x + (fastrand::f32() - 0.5) * b.radius * 1.4,
                            y: b.y + (fastrand::f32() - 0.5) * b.radius,
                            vy: -6.0 - fastrand::f32() * 10.0,
                            life: 0.0,
                            max_life: 0.45 + fastrand::f32() * 0.25,
                            kind: ParticleKind::Sparkle,
                        });
                    }
                    return false;
                }
            }

            if b.y > surface_y + 6.0 {
                b.alpha -= dt * 1.8;
            }
            if fastrand::f32() < dt * 26.0 && b.alpha > 0.2 {
                trail.push(FallingSnow {
                    x: b.x + (fastrand::f32() - 0.5) * b.radius,
                    y: b.y + (fastrand::f32() - 0.5) * b.radius,
                    vx: -b.vx * 0.25 + (fastrand::f32() - 0.5) * 12.0,
                    vy: -6.0 + fastrand::f32() * 12.0,
                    size: 1,
                    alpha: b.alpha * 0.9,
                });
            }
            b.alpha > 0.03 && b.y < max_y && b.x > -10.0 && b.x < max_x
        });

        self.launched_snowballs.extend(mini_chunks);
        self.falling_snow.extend(trail);
        self.particles.extend(burst_sparkles);
    }

    fn update_particles(&mut self, dt: f32) {
        self.particles.retain_mut(|p| {
            p.life += dt;
            p.y += p.vy * dt;
            p.x += (p.life * 4.0).sin() * 4.0 * dt;
            p.life < p.max_life
        });
    }

    fn update_cat(&mut self, dt: f32) {
        self.state_timer -= dt;
        if self.pet_decay_timer > 0.0 {
            self.pet_decay_timer -= dt;
            if self.pet_decay_timer <= 0.0 {
                self.pet_count = 0;
            }
        }
        let win_left = self.win_left_logical;
        let win_right = self.win_left_logical + (self.win_width_logical as f32);

        match self.state {
            CatState::Held => {}
            CatState::ClimbingIn => {
                // Climb up from behind the window's top edge with a cute little climb wiggle
                self.cat_y -= 54.0 * dt;
                self.cat_x += (self.time * 20.0).sin() * 6.0 * dt;
                self.cat_x = self.cat_x.clamp(win_left + 16.0, win_right - 16.0);
                if self.cat_y <= self.surface_y_logical - 4.0 {
                    self.cat_y = self.surface_y_logical - 4.0;
                    self.cat_vy = 18.0;
                    self.state = CatState::Dropping;
                }
            }
            CatState::Dropping => {
                // Snappy, weighty gravity when dropped!
                self.cat_vy = (self.cat_vy + 520.0 * dt).min(280.0);
                self.cat_y += self.cat_vy * dt;
                if self.cat_y >= self.surface_y_logical {
                    let impact = self.cat_vy;
                    self.cat_y = self.surface_y_logical;
                    self.cat_vy = 0.0;
                    self.state = CatState::Idle;
                    self.state_timer = 0.45;
                    if impact > 70.0 {
                        for _ in 0..6 {
                            self.falling_snow.push(FallingSnow {
                                x: self.cat_x + (fastrand::f32() - 0.5) * 16.0,
                                y: self.surface_y_logical - 1.5,
                                vx: (fastrand::f32() - 0.5) * 28.0,
                                vy: -12.0 - fastrand::f32() * 16.0,
                                size: 1,
                                alpha: 0.95,
                            });
                        }
                    }
                }
            }
            CatState::Happy => {
                self.cat_y = self.surface_y_logical;
                if self.state_timer <= 0.0 {
                    self.state = CatState::Idle;
                    self.state_timer = 0.45;
                }
            }
            CatState::Idle => {
                self.cat_y = self.surface_y_logical;
                if self.state_timer <= 0.0 {
                    let ready_for_nap = self.pushes_since_nap >= 3
                        || (self.pushes_since_nap >= 2 && fastrand::f32() < 0.65);
                    if ready_for_nap {
                        self.pushes_since_nap = 0;
                        self.next_nap_duration = 9.0 + fastrand::f32() * 6.0;
                        self.state = CatState::Sitting;
                        self.state_timer = 1.2 + fastrand::f32() * 0.8;
                    } else if let Some((col, push_dir)) = self.find_deepest_snow_target() {
                        self.state = CatState::WalkingToSnow {
                            target_col: col,
                            push_dir,
                        };
                    } else {
                        self.next_nap_duration = 9.0 + fastrand::f32() * 6.0;
                        self.state = CatState::Sitting;
                        self.state_timer = 1.4 + fastrand::f32() * 1.0;
                    }
                }
            }
            CatState::Sitting => {
                self.cat_y = self.surface_y_logical;
                if self.state_timer <= 0.0 {
                    self.state = CatState::Stretching;
                    self.state_timer = 0.9;
                    self.anim_frame = 0;
                }
            }
            CatState::Stretching => {
                self.cat_y = self.surface_y_logical;
                if self.state_timer <= 0.0 {
                    self.state = CatState::Sleeping;
                    self.state_timer = self.next_nap_duration.max(9.0);
                    self.zzz_accum = 0.0;
                }
            }
            CatState::Sleeping => {
                self.cat_y = self.surface_y_logical;
                self.zzz_accum += dt;
                if self.zzz_accum >= 1.3 {
                    self.zzz_accum = 0.0;
                    let dir = if self.facing_right { 1.0 } else { -1.0 };
                    self.particles.push(FloatingParticle {
                        x: self.cat_x + dir * 10.0,
                        y: self.cat_y - 22.0,
                        vy: -8.0,
                        life: 0.0,
                        max_life: 1.6,
                        kind: ParticleKind::Zzz,
                    });
                }
                // Stay asleep for the full nap unless snow piles up noticeably (> 6.5px)
                let max_snow = self.snow_columns.iter().copied().fold(0.0f32, f32::max);
                if self.state_timer <= 0.0 || max_snow > 6.5 {
                    self.state = CatState::Idle;
                    self.state_timer = 0.4;
                }
            }
            CatState::Panicking { flee_dir } => {
                self.cat_y = self.surface_y_logical;
                self.facing_right = flee_dir > 0;
                let dir_f = flee_dir as f32;
                let speed = 115.0;
                self.cat_x += dir_f * speed * dt;

                // Kick up frantic little snow puffs behind the running cat
                if fastrand::f32() < dt * 22.0 {
                    self.falling_snow.push(FallingSnow {
                        x: self.cat_x - dir_f * 8.0 + (fastrand::f32() - 0.5) * 6.0,
                        y: self.surface_y_logical - 1.5,
                        vx: -dir_f * (12.0 + fastrand::f32() * 16.0),
                        vy: -10.0 - fastrand::f32() * 14.0,
                        size: 1,
                        alpha: 0.9,
                    });
                }

                let min_x = win_left + 16.0;
                let max_x = (win_right - 16.0).max(min_x);
                let hit_edge = (flee_dir > 0 && self.cat_x >= max_x)
                    || (flee_dir < 0 && self.cat_x <= min_x);
                self.cat_x = self.cat_x.clamp(min_x, max_x);

                if hit_edge || self.state_timer <= 0.0 {
                    self.state = CatState::Idle;
                    self.state_timer = 0.4;
                }
            }
            CatState::WalkingToSnow {
                target_col,
                push_dir,
            } => {
                self.cat_y = self.surface_y_logical;
                let approach_offset = -(push_dir as f32) * 20.0;
                let mut target_x = win_left + target_col as f32 + approach_offset;
                if push_dir < 0 {
                    target_x =
                        target_x.clamp(win_left + 28.0, (win_right - 16.0).max(win_left + 28.0));
                } else {
                    target_x =
                        target_x.clamp(win_left + 16.0, (win_right - 28.0).max(win_left + 16.0));
                }
                let dx = target_x - self.cat_x;
                let speed = 64.0;
                if dx.abs() <= 4.5 {
                    self.cat_x = target_x;
                    self.facing_right = push_dir > 0;
                    self.state = CatState::PushingSnow { push_dir };
                    self.carried_snow = 0.0;
                    self.snowball_angle = 0.0;
                } else {
                    self.facing_right = dx > 0.0;
                    self.cat_x += dx.signum() * speed * dt;
                    // Only occasionally kick loose a tiny bit of snow while walking
                    let paw_col = (self.cat_x - win_left).round() as isize;
                    let mut touched_snow = false;
                    for offset in -4..=4 {
                        let c = paw_col + offset;
                        if c >= 0 && (c as usize) < self.snow_columns.len() {
                            let idx = c as usize;
                            if self.snow_columns[idx] > 0.6 {
                                self.snow_columns[idx] -= self.snow_columns[idx].min(2.2 * dt);
                                touched_snow = true;
                            }
                        }
                    }
                    if touched_snow && fastrand::f32() < dt * 4.0 {
                        let dir_back = if self.facing_right { -1.0 } else { 1.0 };
                        self.falling_snow.push(FallingSnow {
                            x: self.cat_x + (fastrand::f32() - 0.5) * 10.0,
                            y: self.surface_y_logical - 1.0,
                            vx: dir_back * (6.0 + fastrand::f32() * 10.0),
                            vy: 8.0 + fastrand::f32() * 14.0,
                            size: 1,
                            alpha: 0.9,
                        });
                    }
                }
            }
            CatState::PushingSnow { push_dir } => {
                self.cat_y = self.surface_y_logical;
                self.facing_right = push_dir > 0;
                let dir_f = push_dir as f32;
                let speed = 50.0;
                self.cat_x += dir_f * speed * dt;

                // Sweep full span from under cat paws through the snowball ahead
                let cat_col = (self.cat_x - win_left).round() as isize;
                let (span_start, span_end) = if push_dir > 0 { (-6, 24) } else { (-24, 6) };
                let mut scooped = 0.0f32;
                for offset in span_start..=span_end {
                    let c = cat_col + offset;
                    if c >= 0 && (c as usize) < self.snow_columns.len() {
                        let idx = c as usize;
                        if self.snow_columns[idx] > 0.02 {
                            let take = self.snow_columns[idx].min(32.0 * dt);
                            self.snow_columns[idx] -= take;
                            scooped += take;
                        }
                    }
                }

                // Grow snowball gradually up to MAX_SNOWBALL; overflow bursts into extra snow spray!
                let raw_gain = scooped * 0.14;
                let capped_gain = raw_gain.min(6.5 * dt);
                let prev = self.carried_snow;
                self.carried_snow = (self.carried_snow + capped_gain).min(MAX_SNOWBALL);
                let overflow = ((prev + raw_gain) - MAX_SNOWBALL).max(0.0);

                if let Some((ball_x, ball_y, radius)) = self.active_snowball() {
                    self.snowball_angle += dir_f * speed * dt / radius.max(2.0);

                    if overflow > 0.02 {
                        let extra = ((overflow * 5.0).ceil() as usize).clamp(1, 5);
                        for _ in 0..extra {
                            let a = fastrand::f32() * std::f32::consts::TAU;
                            self.falling_snow.push(FallingSnow {
                                x: ball_x + a.cos() * radius * 0.85,
                                y: ball_y + a.sin() * radius * 0.65,
                                vx: dir_f * (12.0 + fastrand::f32() * 20.0)
                                    + (fastrand::f32() - 0.5) * 16.0,
                                vy: -14.0 - fastrand::f32() * 20.0,
                                size: if fastrand::u8(0..2) == 0 { 2 } else { 1 },
                                alpha: 1.0,
                            });
                        }
                    } else if fastrand::f32() < dt * 10.0 {
                        self.falling_snow.push(FallingSnow {
                            x: ball_x + dir_f * radius * 0.7,
                            y: self.surface_y_logical - 1.5,
                            vx: dir_f * (8.0 + fastrand::f32() * 14.0),
                            vy: -10.0 - fastrand::f32() * 12.0,
                            size: 1,
                            alpha: 0.9,
                        });
                    }
                }

                let reached_edge = (push_dir > 0 && self.cat_x >= win_right - 16.0)
                    || (push_dir < 0 && self.cat_x <= win_left + 16.0);
                if reached_edge {
                    self.cat_x = self.cat_x.clamp(win_left + 16.0, win_right - 16.0);
                    let len = self.snow_columns.len();
                    let edge_range = if push_dir > 0 {
                        len.saturating_sub(24)..len
                    } else {
                        0..24.min(len)
                    };
                    for idx in edge_range {
                        self.carried_snow =
                            (self.carried_snow + self.snow_columns[idx] * 0.12).min(MAX_SNOWBALL);
                        self.snow_columns[idx] = 0.0;
                    }

                    // Launch the rolling snowball off the edge — it tips over and shatters mid-air!
                    let ratio = (self.carried_snow / MAX_SNOWBALL).clamp(0.0, 1.0);
                    let radius = 2.5 + ratio * 5.5;
                    let (launch_x, launch_vx, launch_vy, ang_vel) = if self.is_maximized {
                        let ex = if push_dir > 0 {
                            win_right - radius - 4.0
                        } else {
                            win_left + radius + 4.0
                        };
                        (ex, -dir_f * 14.0, -14.0, -dir_f * 7.5)
                    } else {
                        let ex = if push_dir > 0 { win_right } else { win_left };
                        (ex, dir_f * 26.0, -18.0, dir_f * 9.0)
                    };

                    if self.carried_snow > 0.3 {
                        self.launched_snowballs.push(RollingSnowball {
                            x: launch_x,
                            y: self.surface_y_logical - radius,
                            vx: launch_vx,
                            vy: launch_vy,
                            radius,
                            angle: self.snowball_angle,
                            angular_vel: ang_vel,
                            alpha: 1.0,
                            shatter_timer: Some(0.14),
                        });
                    }

                    // Immediate shove-off snow puff at the corner
                    let chunks = ((self.carried_snow * 0.9).ceil() as usize).clamp(6, 16);
                    for _ in 0..chunks {
                        self.falling_snow.push(FallingSnow {
                            x: launch_x + (fastrand::f32() - 0.5) * radius * 1.4,
                            y: self.surface_y_logical - radius + (fastrand::f32() - 0.5) * radius,
                            vx: launch_vx * 0.7 + (fastrand::f32() - 0.5) * 18.0,
                            vy: launch_vy * 0.8 + (fastrand::f32() - 0.5) * 18.0,
                            size: if fastrand::u8(0..2) == 0 { 2 } else { 1 },
                            alpha: 1.0,
                        });
                    }

                    self.carried_snow = 0.0;
                    self.snowball_angle = 0.0;
                    self.pushes_since_nap = self.pushes_since_nap.saturating_add(1);
                    self.state = CatState::Idle;
                    self.state_timer = 0.35 + fastrand::f32() * 0.3;
                }
            }
        }
    }

    fn find_deepest_snow_target(&self) -> Option<(usize, i8)> {
        let len = self.snow_columns.len();
        if len < 8 {
            return None;
        }

        // Verify there is a meaningful pile worth clearing.
        let mut peak_avg = 0.0f32;
        for i in 0..len {
            let start = i.saturating_sub(3);
            let end = (i + 4).min(len);
            let sum: f32 = self.snow_columns[start..end].iter().sum();
            let avg = sum / ((end - start) as f32);
            if avg > peak_avg {
                peak_avg = avg;
            }
        }
        if peak_avg < 1.5 {
            return None;
        }

        // Prefix sums allow O(1) total snow queries for any left/right sweep.
        let mut prefix = Vec::with_capacity(len + 1);
        prefix.push(0.0f32);
        let mut running = 0.0f32;
        for &h in &self.snow_columns {
            running += h;
            prefix.push(running);
        }
        let total_snow = running;
        let cat_col = (self.cat_x - self.win_left_logical).clamp(0.0, (len - 1) as f32);

        let mut best_target: Option<(usize, i8)> = None;
        let mut best_score = 0.0f32;

        // Evaluate candidate sweep start columns where snow actually exists.
        // Score favors clearing the most snow per unit of push + walk distance,
        // so the cat starts at the inner edge of a snow bank and sweeps toward the nearer edge.
        for col in 0..len {
            if self.snow_columns[col] < 1.0 {
                continue;
            }
            let walk_dist = (cat_col - col as f32).abs();

            // Option A: push right (clears col..len off the right edge)
            let right_snow = total_snow - prefix[col];
            let right_push_dist = (len - col) as f32;
            let right_score = right_snow / (right_push_dist + walk_dist + 12.0);
            if right_score > best_score {
                best_score = right_score;
                best_target = Some((col, 1));
            }

            // Option B: push left (clears 0..=col off the left edge)
            let left_snow = prefix[col + 1];
            let left_push_dist = (col + 1) as f32;
            let left_score = left_snow / (left_push_dist + walk_dist + 12.0);
            if left_score > best_score {
                best_score = left_score;
                best_target = Some((col, -1));
            }
        }

        best_target
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crate::menu::ContextMenu;
    use crate::renderer::{render_scene, FrameBuffer};

    #[test]
    fn snow_accumulates_and_cat_clears_it() {
        let mut sim = Simulation::new(360, false);
        let mut saw_push = false;
        let mut saw_launched_ball = false;
        for _ in 0..(28 * 60) {
            sim.step(1.0 / 60.0);
            if matches!(sim.state, CatState::PushingSnow { .. }) {
                saw_push = true;
            }
            if !sim.launched_snowballs.is_empty() {
                saw_launched_ball = true;
            }
        }
        assert!(saw_push, "cat should enter PushingSnow state when snow builds up");
        assert!(
            saw_launched_ball,
            "cat should launch a rolling snowball off the edge"
        );
    }

    #[test]
    fn repeated_petting_puts_cat_to_sleep() {
        let mut sim = Simulation::new(300, false);
        sim.cat_y = sim.surface_y_logical;
        sim.state = CatState::Idle;
        for _ in 0..4 {
            sim.pet_cat();
        }
        assert_eq!(sim.state, CatState::Stretching);
        for _ in 0..70 {
            sim.step(1.0 / 60.0);
        }
        assert_eq!(sim.state, CatState::Sleeping);
    }

    #[test]
    fn falling_snowflakes_stay_within_window_width() {
        let mut sim = Simulation::new(400, false);
        let left = sim.win_left_logical;
        let right = left + sim.win_width_logical as f32;
        for _ in 0..240 {
            sim.step(1.0 / 60.0);
            for f in &sim.snowflakes {
                assert!(
                    f.x >= left && f.x <= right,
                    "snowflake x={} leaked outside [{}, {}]",
                    f.x,
                    left,
                    right
                );
            }
        }
    }

    #[test]
    fn petting_and_rendering_produce_non_empty_pixels() {
        let cfg = AppConfig::default();
        let mut sim = Simulation::new(300, false);
        sim.cat_y = sim.surface_y_logical;
        sim.state = CatState::Idle;
        sim.pet_cat();
        assert_eq!(sim.state, CatState::Happy);
        assert!(!sim.particles.is_empty());

        let mut fb = FrameBuffer::new(1, 1);
        let menu = ContextMenu::default();
        render_scene(&mut fb, &sim, &cfg, &menu);
        assert!(
            fb.data.iter().any(|&b| b != 0),
            "rendered frame should have visible pixels"
        );
    }

    #[test]
    fn restore_snow_preserves_and_resamples_levels() {
        let mut sim = Simulation::new(300, false);
        sim.snow_columns[50] = 9.5;
        let saved = sim.snow_columns.clone();

        // Switch to another window (resets snow)
        sim.resize_for_window(500, false, true);
        assert_eq!(sim.snow_columns[50], 0.0);

        // Switch back to original window (even if resized slightly)
        sim.resize_for_window(300, false, true);
        sim.restore_snow(&saved);
        assert!((sim.snow_columns[50] - 9.5).abs() < 1e-4);
    }

    #[test]
    fn heavy_snow_sheds_automatically() {
        let mut sim = Simulation::new(300, false);
        sim.state = CatState::Sleeping;
        sim.state_timer = 30.0;
        sim.cat_y = sim.surface_y_logical;

        for col in 120..160 {
            sim.snow_columns[col] = MAX_SNOW_HEIGHT;
        }
        let initial_sum: f32 = sim.snow_columns[120..160].iter().sum();

        let mut saw_falling = false;
        for _ in 0..180 {
            sim.step(1.0 / 60.0);
            if !sim.falling_snow.is_empty() {
                saw_falling = true;
            }
        }
        let final_sum: f32 = sim.snow_columns[120..160].iter().sum();
        assert!(
            final_sum < initial_sum,
            "heavy snow pile should shed some snow automatically"
        );
        assert!(
            saw_falling,
            "shedding snow should spawn falling snow particles"
        );
    }

    #[test]
    fn right_side_snow_bank_pushes_right_from_inner_edge() {
        let mut sim = Simulation::new(800, false);
        sim.cat_x = sim.win_left_logical + 200.0;
        sim.cat_y = sim.surface_y_logical;
        sim.state = CatState::Idle;

        // Heavy snow bank spanning slightly left of center all the way to the right edge
        for col in 350..790 {
            sim.snow_columns[col] = 10.0;
        }

        let (target_col, push_dir) = sim
            .find_deepest_snow_target()
            .expect("should find snow bank target");
        assert_eq!(push_dir, 1, "should push right to clear the whole right-side bank");
        assert!(
            (345..=370).contains(&target_col),
            "should start near the inner edge of the bank, got {target_col}"
        );
    }
}
