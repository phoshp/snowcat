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
            CatPalette::OrangeTabby => "Turuncu Tekir",
            CatPalette::Black => "Siyah Kedi",
            CatPalette::White => "Beyaz Kedi",
            CatPalette::Tuxedo => "Smokin Kedi",
            CatPalette::Calico => "Calico Kedi",
        }
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&p| p == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnowIntensity {
    Light,
    Normal,
    Blizzard,
}

impl SnowIntensity {
    pub const ALL: [SnowIntensity; 3] = [
        SnowIntensity::Light,
        SnowIntensity::Normal,
        SnowIntensity::Blizzard,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SnowIntensity::Light => "Hafif",
            SnowIntensity::Normal => "Normal",
            SnowIntensity::Blizzard => "Tipi",
        }
    }

    /// Snowflakes spawned per second per 100 logical pixels of window width.
    pub fn spawn_rate_per_100px(self) -> f32 {
        match self {
            SnowIntensity::Light => 2.5,
            SnowIntensity::Normal => 6.0,
            SnowIntensity::Blizzard => 13.0,
        }
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&s| s == self).unwrap_or(1);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub palette: CatPalette,
    pub snow_intensity: SnowIntensity,
    /// Pixel art integer scale factor: 1, 2, or 3 (default 3 -> 48px cat).
    pub scale: u32,
    pub santa_hat: bool,
    pub paused: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            palette: CatPalette::OrangeTabby,
            snow_intensity: SnowIntensity::Normal,
            scale: 1,
            santa_hat: true,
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
        let mut cfg: Self = toml::from_str(&raw).unwrap_or_default();
        cfg.scale = cfg.scale.clamp(1, 3);
        cfg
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
