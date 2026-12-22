use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatPalette {
    OrangeTabby,
    Black,
    White,
    Tuxedo,
    Calico,
}

impl CatPalette {
    pub const ALL: [CatPalette; 5] = [
        CatPalette::OrangeTabby,
        CatPalette::Black,
        CatPalette::White,
        CatPalette::Tuxedo,
        CatPalette::Calico,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CatPalette::OrangeTabby => "Orange Tabby",
            CatPalette::Black => "Black",
            CatPalette::White => "White",
            CatPalette::Tuxedo => "Tuxedo",
            CatPalette::Calico => "Calico",
        }
    }

    pub fn swatch_rgb(self) -> (u8, u8, u8) {
        match self {
            CatPalette::OrangeTabby => (242, 152, 62),
            CatPalette::Black => (54, 58, 74),
            CatPalette::White => (242, 245, 252),
            CatPalette::Tuxedo => (78, 84, 102),
            CatPalette::Calico => (236, 146, 76),
        }
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&p| p == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub palette: CatPalette,
    pub paused: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            palette: CatPalette::OrangeTabby,
            paused: false,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> Option<PathBuf> {
        let dirs = ProjectDirs::from("dev", "snowcat", "snowcat")?;
        Some(dirs.config_dir().join("config.toml"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            let cfg = Self::default();
            cfg.save();
            return cfg;
        };
        toml::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(serialized) = toml::to_string_pretty(self) {
            let _ = fs::write(&path, serialized);
        }
    }
}
