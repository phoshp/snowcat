use crate::config::{AppConfig, CatPalette, SnowIntensity};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    CyclePalette,
    SetPalette(CatPalette),
    CycleSnowIntensity,
    SetSnowIntensity(SnowIntensity),
    CycleScale,
    SetScale(u32),
    ToggleSantaHat,
    TogglePause,
    ClearSnowNow,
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
}

/// In-overlay pixel-art right-click context menu.
#[derive(Debug, Clone)]
pub struct ContextMenu {
    pub open: bool,
    pub anchor_x: i32,
    pub anchor_y: i32,
    pub hovered: Option<usize>,
    pub items: Vec<ContextMenuItem>,
}

impl Default for ContextMenu {
    fn default() -> Self {
        Self {
            open: false,
            anchor_x: 0,
            anchor_y: 0,
            hovered: None,
            items: Vec::new(),
        }
    }
}

impl ContextMenu {
    pub const ITEM_H: i32 = 18;
    pub const PADDING: i32 = 4;
    pub const WIDTH: i32 = 168;

    pub fn open_at(&mut self, x: i32, y: i32, cfg: &AppConfig, overlay_w: i32, overlay_h: i32) {
        self.rebuild_items(cfg);
        let h = self.height();
        let clamped_x = x.clamp(2, (overlay_w - Self::WIDTH - 2).max(2));
        let clamped_y = y.clamp(2, (overlay_h - h - 2).max(2));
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
                label: format!("Kedi: {}", cfg.palette.label()),
                action: MenuAction::CyclePalette,
            },
            ContextMenuItem {
                label: format!("Kar: {}", cfg.snow_intensity.label()),
                action: MenuAction::CycleSnowIntensity,
            },
            ContextMenuItem {
                label: format!("Boyut: {}x", cfg.scale),
                action: MenuAction::CycleScale,
            },
            ContextMenuItem {
                label: format!(
                    "Noel Sapkasi: {}",
                    if cfg.santa_hat { "Acik" } else { "Kapali" }
                ),
                action: MenuAction::ToggleSantaHat,
            },
            ContextMenuItem {
                label: if cfg.paused {
                    "Devam Et".to_string()
                } else {
                    "Duraklat".to_string()
                },
                action: MenuAction::TogglePause,
            },
            ContextMenuItem {
                label: "Kari Temizle".to_string(),
                action: MenuAction::ClearSnowNow,
            },
            ContextMenuItem {
                label: "Cikis".to_string(),
                action: MenuAction::Quit,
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
