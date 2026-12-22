#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod autostart;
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
use std::collections::HashMap;
use std::thread;
use std::time::{Duration, Instant};
use tray::TrayHandle;

const FRAME_TIME: Duration = Duration::from_millis(16); // ~60 FPS
const DOUBLE_CLICK_MS: u128 = 360;
const DRAG_THRESHOLD_PX: i32 = 5;
const MAX_SAVED_WINDOWS: usize = 64;

fn compute_inside_top(win: WindowInfo) -> bool {
    win.is_maximized || (win.y - win.monitor_top) < simulation::TOP_HEIGHT_LOGICAL
}

fn save_window_snow(
    snow_memory: &mut HashMap<u64, Vec<f32>>,
    tracked_win: Option<WindowInfo>,
    sim: &Simulation,
) {
    if let Some(prev) = tracked_win {
        if snow_memory.len() >= MAX_SAVED_WINDOWS && !snow_memory.contains_key(&prev.id) {
            if let Some(&oldest_key) = snow_memory.keys().next() {
                snow_memory.remove(&oldest_key);
            }
        }
        snow_memory.insert(prev.id, sim.snow_columns.clone());
    }
}

fn main() {
    let mut cfg = AppConfig::load();
    autostart::sync(cfg.autostart);
    let tray = TrayHandle::spawn(&cfg);
    let mut overlay = match create_overlay() {
        Ok(o) => o,
        Err(err) => {
            eprintln!("Failed to start SnowCat: {err}");
            return;
        }
    };

    let mut gpu = GpuRenderer::new();
    let mut sim = Simulation::new(600, false);
    let mut fb = FrameBuffer::new(600, 110);
    let mut context_menu = ContextMenu::default();

    let mut tracked_win: Option<WindowInfo> = None;
    let mut tracked_inside_top = false;
    let mut pinned_win_id: Option<u64> = None;
    let mut snow_memory: HashMap<u64, Vec<f32>> = HashMap::new();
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
            if apply_menu_action(action, &mut cfg, &mut sim, &tray, tracked_win, &mut snow_memory) {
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
                            sim.update_drag_local(local_x, local_y);
                        }
                    }
                }
                OverlayEvent::LeftDown {
                    local_x, local_y, ..
                } => {
                    if context_menu.open {
                        if let Some(action) = context_menu.click(local_x, local_y) {
                            if apply_menu_action(
                                action,
                                &mut cfg,
                                &mut sim,
                                &tray,
                                tracked_win,
                                &mut snow_memory,
                            ) {
                                running = false;
                            }
                        }
                        continue;
                    }
                    if sim.cat_bounds_px().contains(local_x, local_y) {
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
                        if let Some(drop_win) = overlay.window_at_point(global_x, global_y) {
                            let switched = tracked_win.map(|w| w.id) != Some(drop_win.id);
                            if switched {
                                save_window_snow(&mut snow_memory, tracked_win, &sim);
                                overlay.focus_window(drop_win.id);
                                pinned_win_id = Some(drop_win.id);
                                let inside = compute_inside_top(drop_win);
                                tracked_win = Some(drop_win);
                                tracked_inside_top = inside;
                                sim.resize_for_window(drop_win.width, inside, true);
                                if let Some(saved) = snow_memory.get(&drop_win.id) {
                                    sim.restore_snow(saved);
                                }
                            } else {
                                sim.end_drag();
                            }
                        } else {
                            sim.end_drag();
                        }
                    } else {
                        let now = Instant::now();
                        let is_double = last_click_time
                            .map(|t| now.duration_since(t).as_millis() <= DOUBLE_CLICK_MS)
                            .unwrap_or(false);
                        if is_double {
                            last_click_time = None;
                            sim.trigger_happy_burst();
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

        // 3. Poll active window geometry every frame (60 Hz)
        if !is_dragging {
            let active = overlay.active_window();
            let next_win = if let Some(pin_id) = pinned_win_id {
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
                    let inside_top = compute_inside_top(win);
                    let changed_window = tracked_win.map(|w| w.id) != Some(win.id);
                    let changed_geom = tracked_win != Some(win) || tracked_inside_top != inside_top;

                    if changed_window {
                        save_window_snow(&mut snow_memory, tracked_win, &sim);
                        context_menu.close();
                        sim.resize_for_window(win.width, inside_top, true);
                        if let Some(saved) = snow_memory.get(&win.id) {
                            sim.restore_snow(saved);
                        }
                    } else if changed_geom {
                        let shrink_flee_dir = if let Some(prev) = tracked_win {
                            if win.width + 3 < prev.width {
                                let left_moved_in = win.x > prev.x + 2;
                                let right_moved_in = (win.x + win.width) < (prev.x + prev.width - 2);
                                if left_moved_in && !right_moved_in {
                                    // Keep cat's world X consistent while left edge squeezes in
                                    sim.cat_x -= (win.x - prev.x) as f32;
                                    Some(1i8) // flee right
                                } else if right_moved_in {
                                    Some(-1i8) // flee left
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        } else {
                            None
                        };
                        sim.resize_for_window(win.width, inside_top, false);
                        if let Some(flee_dir) = shrink_flee_dir {
                            sim.trigger_panic(flee_dir);
                        }
                    }

                    tracked_win = Some(win);
                    tracked_inside_top = inside_top;

                    let overlay_w = sim.overlay_w_logical as u32;
                    let overlay_h = sim.overlay_h_logical as u32;
                    let ox = win.x - sim.win_left_logical.round() as i32;
                    let oy = if inside_top {
                        win.y
                    } else {
                        win.y - sim.surface_y_logical.round() as i32
                    };

                    overlay.set_geometry(ox, oy, overlay_w, overlay_h);
                    overlay.set_visible(true);
                }
                _ => {
                    save_window_snow(&mut snow_memory, tracked_win, &sim);
                    tracked_win = None;
                    overlay.set_visible(false);
                }
            }
        }

        // 4. Step simulation & render frame
        if let Some(mut win) = tracked_win {
            if !win.is_fullscreen && !cfg.paused {
                sim.step(dt);
                if let Some(ref mut gpu_ren) = gpu {
                    gpu_ren.render(&mut fb, &sim, &cfg, &context_menu);
                } else {
                    render_scene(&mut fb, &sim, &cfg, &context_menu);
                }

                // Re-sync window position right before present so UpdateLayeredWindow never
                // stamps the overlay back to a stale pre-GPU-render coordinate!
                if !is_dragging {
                    if let Some(fresh) = overlay.window_by_id(win.id) {
                        if fresh.x != win.x || fresh.y != win.y {
                            win.x = fresh.x;
                            win.y = fresh.y;
                            tracked_win = Some(win);
                            let ox = win.x - sim.win_left_logical.round() as i32;
                            let oy = if tracked_inside_top {
                                win.y
                            } else {
                                win.y - sim.surface_y_logical.round() as i32
                            };
                            overlay.set_geometry(ox, oy, fb.width, fb.height);
                        }
                    }
                }

                let mut interactive = vec![sim.cat_bounds_px()];
                if let Some(m) = context_menu.bounds() {
                    interactive.push(m);
                }
                overlay.set_interactive_rects(&interactive);
                overlay.present(&fb);
            }
        }

        // 5. High-frequency (~500 Hz) inter-frame position lock while waiting for next 60 FPS frame
        while frame_start.elapsed() < FRAME_TIME {
            if !is_dragging {
                if let Some(mut win) = tracked_win {
                    if !win.is_fullscreen && !cfg.paused {
                        if let Some(fresh) = overlay.window_by_id(win.id) {
                            if fresh.x != win.x || fresh.y != win.y {
                                win.x = fresh.x;
                                win.y = fresh.y;
                                tracked_win = Some(win);
                                let ox = win.x - sim.win_left_logical.round() as i32;
                                let oy = if tracked_inside_top {
                                    win.y
                                } else {
                                    win.y - sim.surface_y_logical.round() as i32
                                };
                                overlay.set_geometry(ox, oy, fb.width, fb.height);
                            }
                        }
                    }
                }
            }
            let remaining = FRAME_TIME.saturating_sub(frame_start.elapsed());
            if remaining.is_zero() {
                break;
            }
            thread::sleep(remaining.min(Duration::from_millis(2)));
        }
    }
}

/// Applies a menu action and returns `true` if the application should quit.
fn apply_menu_action(
    action: MenuAction,
    cfg: &mut AppConfig,
    sim: &mut Simulation,
    tray: &TrayHandle,
    tracked_win: Option<WindowInfo>,
    snow_memory: &mut HashMap<u64, Vec<f32>>,
) -> bool {
    match action {
        MenuAction::CyclePalette => cfg.palette = cfg.palette.next(),
        MenuAction::SetPalette(p) => cfg.palette = p,
        MenuAction::ClearSnowNow => {
            sim.clear_snow();
            if let Some(w) = tracked_win {
                snow_memory.remove(&w.id);
            }
        }
        MenuAction::TogglePause => cfg.paused = !cfg.paused,
        MenuAction::ToggleAutostart => {
            cfg.autostart = !cfg.autostart;
            autostart::sync(cfg.autostart);
        }
        MenuAction::Quit => return true,
    }
    cfg.save();
    tray.sync_config(cfg);
    false
}
