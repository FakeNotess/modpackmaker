use crate::error::Result;
use crate::model::Side;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Persistent user preferences stored under the OS config directory (`settings.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub curseforge_api_key: String,
    #[serde(default)]
    pub default_side: Side,
    #[serde(default = "default_font_size")]
    pub editor_font_size: u8,
}

fn default_font_size() -> u8 {
    12
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            curseforge_api_key: String::new(),
            default_side: Side::Both,
            editor_font_size: default_font_size(),
        }
    }
}

impl AppSettings {
    pub fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("modpack-studio").join("settings.toml"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        if !path.is_file() {
            return Self::default();
        }
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| toml::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let Some(path) = Self::path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let raw = toml::to_string_pretty(self)?;
        std::fs::write(path, raw)?;
        Ok(())
    }
}

/// Clear all cached `.jar` files and reset the SQLite cache index.
pub fn clear_jar_cache() -> Result<usize> {
    let Some(cache_root) = dirs::cache_dir().map(|d| d.join("modpack-studio")) else {
        return Ok(0);
    };
    let jars_dir = cache_root.join("jars");
    let mut removed = 0usize;
    if jars_dir.is_dir() {
        for entry in std::fs::read_dir(&jars_dir)? {
            let entry = entry?;
            if entry.path().is_file() && std::fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
    }
    let db = cache_root.join("cache_index.sqlite");
    if db.is_file() {
        let _ = std::fs::remove_file(db);
    }
    Ok(removed)
}
