use crate::config::{AppConfig, CatPalette};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    CyclePalette,
    SetPalette(CatPalette),
    ClearSnowNow,
    TogglePause,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn contains(self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

#[derive(Debug, Clone)]
pub struct ContextMenuItem {
    pub label: String,
    pub action: MenuAction,
    pub swatch: Option<(u8, u8, u8)>,
    pub danger: bool,
}

/// Sleek in-overlay English right-click context menu.
#[derive(Debug, Clone, Default)]
pub struct ContextMenu {
    pub open: bool,
    pub anchor_x: i32,
    pub anchor_y: i32,
    pub hovered: Option<usize>,
    pub items: Vec<ContextMenuItem>,
}

impl ContextMenu {
    pub const ITEM_H: i32 = 22;
    pub const PADDING: i32 = 6;
    pub const WIDTH: i32 = 166;

    pub fn open_at(&mut self, x: i32, y: i32, cfg: &AppConfig, overlay_w: i32, overlay_h: i32) {
        self.rebuild_items(cfg);
        let h = self.height();
        let clamped_x = x.clamp(4, (overlay_w - Self::WIDTH - 4).max(4));
        let clamped_y = y.clamp(4, (overlay_h - h - 4).max(4));
        self.anchor_x = clamped_x;
        self.anchor_y = clamped_y;
        self.hovered = None;
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.hovered = None;
    }

    pub fn rebuild_items(&mut self, cfg: &AppConfig) {
        self.items = vec![
            ContextMenuItem {
                label: format!("Cat: {}", cfg.palette.label()),
                action: MenuAction::CyclePalette,
                swatch: Some(cfg.palette.swatch_rgb()),
                danger: false,
            },
            ContextMenuItem {
                label: "Clear Snow".to_string(),
                action: MenuAction::ClearSnowNow,
                swatch: None,
                danger: false,
            },
            ContextMenuItem {
                label: if cfg.paused {
                    "Resume".to_string()
                } else {
                    "Pause".to_string()
                },
                action: MenuAction::TogglePause,
                swatch: None,
                danger: false,
            },
            ContextMenuItem {
                label: "Quit".to_string(),
                action: MenuAction::Quit,
                swatch: None,
                danger: true,
            },
        ];
    }

    pub fn height(&self) -> i32 {
        Self::PADDING * 2 + (self.items.len() as i32) * Self::ITEM_H
    }

    pub fn bounds(&self) -> Option<Rect> {
        if !self.open {
            return None;
        }
        Some(Rect {
            x: self.anchor_x,
            y: self.anchor_y,
            w: Self::WIDTH,
            h: self.height(),
        })
    }

    pub fn item_at(&self, px: i32, py: i32) -> Option<usize> {
        let bounds = self.bounds()?;
        if !bounds.contains(px, py) {
            return None;
        }
        let rel_y = py - self.anchor_y - Self::PADDING;
        if rel_y < 0 {
            return None;
        }
        let idx = (rel_y / Self::ITEM_H) as usize;
        if idx < self.items.len() {
            Some(idx)
        } else {
            None
        }
    }

    pub fn update_hover(&mut self, px: i32, py: i32) {
        self.hovered = self.item_at(px, py);
    }

    pub fn click(&mut self, px: i32, py: i32) -> Option<MenuAction> {
        if let Some(idx) = self.item_at(px, py) {
            let action = self.items[idx].action;
            self.close();
            Some(action)
        } else {
            self.close();
            None
        }
    }
}
