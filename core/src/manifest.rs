use crate::error::{CoreError, Result};
use crate::model::{ModLoader, Platform, Side};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MANIFEST_FILENAME: &str = "pack.toml";
pub const LOCK_FILENAME: &str = "pack.lock";

/// Git-friendly declarative modpack manifest (`pack.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackManifest {
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    pub mc_version: String,
    pub loader: ModLoader,
    #[serde(default)]
    pub loader_version: Option<String>,
    #[serde(default)]
    pub mods: Vec<PackModEntry>,
}

fn default_version() -> String {
    "0.1.0".to_string()
}

/// Single mod entry in `pack.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackModEntry {
    pub name: String,
    pub slug: String,
    pub platform: Platform,
    pub project_id: String,
    #[serde(default)]
    pub version_pin: Option<String>,
    #[serde(default)]
    pub side: Side,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub note: String,
}

fn default_true() -> bool {
    true
}

/// Deterministic lockfile (`pack.lock`) for reproducible modpack installs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackLock {
    pub mc_version: String,
    pub loader: ModLoader,
    #[serde(default)]
    pub locked_mods: Vec<LockedMod>,
}

/// Exact resolved mod artifact in `pack.lock`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedMod {
    pub name: String,
    pub slug: String,
    pub platform: Platform,
    pub project_id: String,
    pub version_id: String,
    pub version_number: String,
    pub side: Side,
    pub enabled: bool,
    pub filename: String,
    pub url: String,
    pub size: u64,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub sha512: Option<String>,
    #[serde(default)]
    pub required_by: Vec<String>,
}

impl PackManifest {
    pub fn path_in(dir: &Path) -> PathBuf {
        dir.join(MANIFEST_FILENAME)
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let path = Self::path_in(dir);
        if !path.exists() {
            return Err(CoreError::ManifestNotFound(dir.display().to_string()));
        }
        let raw = std::fs::read_to_string(&path)?;
        Ok(toml::from_str(&raw)?)
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;
        let raw = toml::to_string_pretty(self)?;
        std::fs::write(Self::path_in(dir), raw)?;
        Ok(())
    }
}

impl PackLock {
    pub fn path_in(dir: &Path) -> PathBuf {
        dir.join(LOCK_FILENAME)
    }

    pub fn load_or_empty(dir: &Path, mc_version: &str, loader: ModLoader) -> Result<Self> {
        let path = Self::path_in(dir);
        if !path.exists() {
            return Ok(Self {
                mc_version: mc_version.to_string(),
                loader,
                locked_mods: Vec::new(),
            });
        }
        let raw = std::fs::read_to_string(&path)?;
        Ok(toml::from_str(&raw)?)
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;
        let raw = toml::to_string_pretty(self)?;
        std::fs::write(Self::path_in(dir), raw)?;
        Ok(())
    }
}

/// Initialize a new `pack.toml` and empty `pack.lock` in `dir`.
pub fn init_pack(
    dir: &Path,
    name: impl Into<String>,
    mc_version: impl Into<String>,
    loader: ModLoader,
) -> Result<PackManifest> {
    let mc_version = mc_version.into();
    let manifest = PackManifest {
        name: name.into(),
        version: default_version(),
        author: String::new(),
        description: String::new(),
        mc_version: mc_version.clone(),
        loader,
        loader_version: None,
        mods: Vec::new(),
    };
    manifest.save(dir)?;
    let lock = PackLock {
        mc_version,
        loader,
        locked_mods: Vec::new(),
    };
    lock.save(dir)?;
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn init_and_roundtrip_manifest_and_lock() {
        let dir = tempdir().unwrap();
        let mut manifest = init_pack(dir.path(), "My Test Pack", "1.21.1", ModLoader::Fabric).unwrap();
        manifest.mods.push(PackModEntry {
            name: "Sodium".to_string(),
            slug: "sodium".to_string(),
            platform: Platform::Modrinth,
            project_id: "AANobbMI".to_string(),
            version_pin: None,
            side: Side::Client,
            enabled: true,
            tags: Vec::new(),
            note: String::new(),
        });
        manifest.save(dir.path()).unwrap();

        let loaded = PackManifest::load(dir.path()).unwrap();
        assert_eq!(loaded, manifest);

        let lock = PackLock::load_or_empty(dir.path(), "1.21.1", ModLoader::Fabric).unwrap();
        assert_eq!(lock.mc_version, "1.21.1");
        assert!(lock.locked_mods.is_empty());
    }
}
