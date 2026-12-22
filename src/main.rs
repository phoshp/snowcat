#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod config;
mod gpu_renderer;
mod menu;
mod platform;
mod renderer;
mod simulation;
mod sprites;
mod tray;

use config::AppConfig;
use gpu_renderer::GpuRenderer;
use menu::{ContextMenu, MenuAction};
use platform::{create_overlay, OverlayEvent, WindowInfo};
use renderer::{render_scene, FrameBuffer};
use simulation::Simulation;
use std::thread;
use std::time::{Duration, Instant};
use tray::TrayHandle;

const FRAME_TIME: Duration = Duration::from_millis(33); // ~30 FPS
const WINDOW_POLL_INTERVAL: Duration = Duration::from_millis(75);
const DOUBLE_CLICK_MS: u128 = 360;
const DRAG_THRESHOLD_PX: i32 = 5;

fn main() {
    let mut cfg = AppConfig::load();
    let tray = TrayHandle::spawn(&cfg);
    let mut overlay = match create_overlay() {
        Ok(o) => o,
        Err(err) => {
            eprintln!("SnowCat baslatilamadi: {err}");
            return;
        }
    };

    let mut gpu = GpuRenderer::new();
    let mut sim = Simulation::new(600, cfg.scale, false);
    let mut fb = FrameBuffer::new(600, 180);
    let mut context_menu = ContextMenu::default();

    let mut tracked_win: Option<WindowInfo> = None;
    let mut pinned_win_id: Option<u64> = None;
    let mut last_win_poll = Instant::now() - WINDOW_POLL_INTERVAL;
    let mut last_frame = Instant::now();

    // Mouse interaction state
    let mut mouse_down = false;
    let mut is_dragging = false;
    let mut down_local_x = 0i32;
    let mut down_local_y = 0i32;
    let mut last_click_time: Option<Instant> = None;

    let mut running = true;
    while running {
        let frame_start = Instant::now();
        let dt = (frame_start - last_frame).as_secs_f32();
        last_frame = frame_start;

        // 1. Process system tray actions
        for action in tray.poll_actions() {
            if apply_menu_action(action, &mut cfg, &mut sim, &tray) {
                running = false;
            }
            if context_menu.open {
                context_menu.rebuild_items(&cfg);
            }
        }
        if !running {
            break;
        }

        // 2. Process overlay mouse events
        for ev in overlay.poll_events() {
            match ev {
                OverlayEvent::Quit => {
                    running = false;
                }
                OverlayEvent::MouseMove {
                    local_x, local_y, ..
                } => {
                    if context_menu.open {
                        context_menu.update_hover(local_x, local_y);
                    }
                    if mouse_down {
                        let dist = (local_x - down_local_x).abs() + (local_y - down_local_y).abs();
                        if !is_dragging && dist >= DRAG_THRESHOLD_PX {
                            is_dragging = true;
                            context_menu.close();
                            sim.begin_drag();
                        }
                        if is_dragging {
                            sim.update_drag_local(local_x, local_y, cfg.scale);
                        }
                    }
                }
                OverlayEvent::LeftDown {
                    local_x, local_y, ..
                } => {
                    if context_menu.open {
                        if let Some(action) = context_menu.click(local_x, local_y) {
                            if apply_menu_action(action, &mut cfg, &mut sim, &tray) {
                                running = false;
                            }
                        }
                        continue;
                    }
                    if sim.cat_bounds_px(cfg.scale).contains(local_x, local_y) {
                        mouse_down = true;
                        is_dragging = false;
                        down_local_x = local_x;
                        down_local_y = local_y;
                    }
                }
                OverlayEvent::LeftUp {
                    global_x, global_y, ..
                } => {
                    if !mouse_down {
                        continue;
                    }
                    mouse_down = false;
                    if is_dragging {
                        is_dragging = false;
                        // Check if dropped onto another window!
                        if let Some(drop_win) = overlay.window_at_point(global_x, global_y) {
                            let switched = tracked_win.map(|w| w.id) != Some(drop_win.id);
                            if switched {
                                overlay.focus_window(drop_win.id);
                                pinned_win_id = Some(drop_win.id);
                                tracked_win = Some(drop_win);
                                sim.resize_for_window(
                                    drop_win.width,
                                    cfg.scale,
                                    drop_win.is_maximized,
                                    true,
                                );
                            } else {
                                sim.end_drag();
                            }
                        } else {
                            sim.end_drag();
                        }
                    } else {
                        // Click (pet or double-click New Year surprise!)
                        let now = Instant::now();
                        let is_double = last_click_time
                            .map(|t| now.duration_since(t).as_millis() <= DOUBLE_CLICK_MS)
                            .unwrap_or(false);
                        if is_double {
                            last_click_time = None;
                            cfg.santa_hat = !cfg.santa_hat;
                            cfg.save();
                            tray.sync_config(&cfg);
                            sim.trigger_new_year_surprise();
                        } else {
                            last_click_time = Some(now);
                            sim.pet_cat();
                        }
                    }
                }
                OverlayEvent::RightDown { local_x, local_y } => {
                    mouse_down = false;
                    is_dragging = false;
                    context_menu.open_at(
                        local_x,
                        local_y,
                        &cfg,
                        fb.width as i32,
                        fb.height as i32,
                    );
                }
            }
        }
        if !running {
            break;
        }

        // 3. Poll active window geometry
        if last_win_poll.elapsed() >= WINDOW_POLL_INTERVAL && !is_dragging {
            last_win_poll = Instant::now();
            let active = overlay.active_window();
            let next_win = if let Some(pin_id) = pinned_win_id {
                // Keep pinned window until the user explicitly focuses a different window
                if active.map(|w| w.id) == Some(pin_id) {
                    pinned_win_id = None;
                    active
                } else if let Some(w) = overlay.window_by_id(pin_id) {
                    Some(w)
                } else {
                    pinned_win_id = None;
                    active
                }
            } else {
                active
            };

            match next_win {
                Some(win) if !win.is_fullscreen && !cfg.paused => {
                    let changed_window = tracked_win.map(|w| w.id) != Some(win.id);
                    let changed_geom = tracked_win != Some(win);
                    tracked_win = Some(win);

                    if changed_window {
                        context_menu.close();
                        sim.resize_for_window(win.width, cfg.scale, win.is_maximized, true);
                    } else if changed_geom {
                        sim.resize_for_window(win.width, cfg.scale, win.is_maximized, false);
                    }

                    let s = cfg.scale.max(1) as i32;
                    let overlay_w = (sim.overlay_w_logical as u32) * (s as u32);
                    let overlay_h = (sim.overlay_h_logical as u32) * (s as u32);
                    let ox = win.x - (sim.win_left_logical.round() as i32) * s;
                    let oy = if win.is_maximized {
                        win.y
                    } else {
                        win.y - (sim.surface_y_logical.round() as i32) * s
                    };

                    overlay.set_geometry(ox, oy, overlay_w, overlay_h);
                    overlay.set_visible(true);
                }
                _ => {
                    tracked_win = None;
                    overlay.set_visible(false);
                }
            }
        }

        // 4. Step simulation & render frame
        if let Some(win) = tracked_win {
            if !win.is_fullscreen && !cfg.paused {
                // Ensure simulation matches current scale if user just changed it
                let expected_w = (sim.overlay_w_logical as u32) * cfg.scale.max(1);
                let expected_h = (sim.overlay_h_logical as u32) * cfg.scale.max(1);
                if fb.width != expected_w || fb.height != expected_h {
                    sim.resize_for_window(win.width, cfg.scale, win.is_maximized, false);
                    let s = cfg.scale.max(1) as i32;
                    let ow = (sim.overlay_w_logical as u32) * (s as u32);
                    let oh = (sim.overlay_h_logical as u32) * (s as u32);
                    let ox = win.x - (sim.win_left_logical.round() as i32) * s;
                    let oy = if win.is_maximized {
                        win.y
                    } else {
                        win.y - (sim.surface_y_logical.round() as i32) * s
                    };
                    overlay.set_geometry(ox, oy, ow, oh);
                }

                sim.step(dt, &cfg);
                if let Some(ref mut gpu_ren) = gpu {
                    gpu_ren.render(&mut fb, &sim, &cfg, &context_menu);
                } else {
                    render_scene(&mut fb, &sim, &cfg, &context_menu);
                }

                let mut interactive = vec![sim.cat_bounds_px(cfg.scale)];
                if let Some(m) = context_menu.bounds() {
                    interactive.push(m);
                }
                overlay.set_interactive_rects(&interactive);
                overlay.present(&fb);
            }
        }

        let elapsed = frame_start.elapsed();
        if elapsed < FRAME_TIME {
            thread::sleep(FRAME_TIME - elapsed);
        }
    }
}

/// Applies a menu action and returns `true` if the application should quit.
fn apply_menu_action(
    action: MenuAction,
    cfg: &mut AppConfig,
    sim: &mut Simulation,
    tray: &TrayHandle,
) -> bool {
    match action {
        MenuAction::CyclePalette => cfg.palette = cfg.palette.next(),
        MenuAction::SetPalette(p) => cfg.palette = p,
        MenuAction::CycleSnowIntensity => cfg.snow_intensity = cfg.snow_intensity.next(),
        MenuAction::SetSnowIntensity(s) => cfg.snow_intensity = s,
        MenuAction::CycleScale => cfg.scale = (cfg.scale % 3) + 1,
        MenuAction::SetScale(s) => cfg.scale = s.clamp(1, 3),
        MenuAction::ToggleSantaHat => {
            cfg.santa_hat = !cfg.santa_hat;
            sim.trigger_new_year_surprise();
        }
        MenuAction::TogglePause => cfg.paused = !cfg.paused,
        MenuAction::ClearSnowNow => sim.clear_snow(),
        MenuAction::Quit => return true,
    }
    cfg.save();
    tray.sync_config(cfg);
    false
}
