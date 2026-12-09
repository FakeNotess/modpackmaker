use crate::error::{CoreError, Result};
use crate::model::{ModLoader, Platform, Side};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;

pub const MANIFEST_FILENAME: &str = "pack.toml";
pub const INDEX_FILENAME: &str = "index.toml";
pub const LEGACY_LOCK_FILENAME: &str = "pack.lock";
pub const STUDIO_DIR: &str = ".studio";
pub const STUDIO_METADATA_FILENAME: &str = ".studio/metadata.json";
pub const PACKWIZ_FORMAT: &str = "packwiz:1.1.0";

/// Compute lowercase hex SHA-256 digest of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Strict `packwiz:1.1.0` `pack.toml` schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackwizPackToml {
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(rename = "pack-format")]
    pub pack_format: String,
    pub index: PackwizIndexRef,
    pub versions: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackwizIndexRef {
    pub file: String,
    #[serde(rename = "hash-format")]
    pub hash_format: String,
    pub hash: String,
}

/// Strict `packwiz` `index.toml` schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackwizIndexToml {
    #[serde(rename = "hash-format")]
    pub hash_format: String,
    #[serde(default)]
    pub files: Vec<PackwizIndexEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackwizIndexEntry {
    pub file: String,
    pub hash: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub metafile: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub preserve: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Strict `packwiz` per-mod/asset `<slug>.pw.toml` metafile schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackwizModToml {
    pub name: String,
    pub filename: String,
    pub side: String,
    pub download: PackwizDownload,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<PackwizUpdate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackwizDownload {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(rename = "hash-format")]
    pub hash_format: String,
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackwizUpdate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modrinth: Option<PackwizModrinthUpdate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curseforge: Option<PackwizCurseForgeUpdate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackwizModrinthUpdate {
    #[serde(rename = "mod-id")]
    pub mod_id: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackwizCurseForgeUpdate {
    #[serde(rename = "file-id")]
    pub file_id: u64,
    #[serde(rename = "project-id")]
    pub project_id: u64,
}

/// Studio-only sidecar metadata stored in `.studio/metadata.json` so root pack files
/// remain clean and 100% `packwiz`-compliant.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioMetadata {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub mods: BTreeMap<String, StudioModMeta>,
    #[serde(default)]
    pub audit_overrides: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioModMeta {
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
    #[serde(default = "default_true")]
    pub is_root: bool,
    #[serde(default)]
    pub version_id: String,
    #[serde(default)]
    pub version_number: String,
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub sha512: Option<String>,
    #[serde(default)]
    pub required_by: Vec<String>,
    #[serde(default)]
    pub license_id: Option<String>,
    #[serde(default)]
    pub allow_mod_distribution: Option<bool>,
}

impl StudioMetadata {
    pub fn path_in(dir: &Path) -> PathBuf {
        dir.join(STUDIO_METADATA_FILENAME)
    }

    pub fn load_or_default(dir: &Path) -> Self {
        let path = Self::path_in(dir);
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        let path = Self::path_in(dir);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let raw = serde_json::to_string_pretty(self)?;
        std::fs::write(path, raw)?;
        Ok(())
    }
}

/// In-memory view of the modpack manifest backed by `packwiz` `pack.toml` + `.studio/metadata.json`.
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

/// Single mod entry in the pack manifest view.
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

/// In-memory resolved mod list backed by `packwiz` `index.toml` + `mods/<slug>.pw.toml` + `.studio/metadata.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackLock {
    pub mc_version: String,
    pub loader: ModLoader,
    #[serde(default)]
    pub locked_mods: Vec<LockedMod>,
}

/// Exact resolved mod artifact tracked in `mods/<slug>.pw.toml` and `.studio/metadata.json`.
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
    pub sha256: Option<String>,
    #[serde(default)]
    pub sha512: Option<String>,
    #[serde(default)]
    pub required_by: Vec<String>,
}

fn extract_loader_from_versions(versions: &BTreeMap<String, String>) -> (ModLoader, Option<String>) {
    for (k, loader) in [
        ("fabric", ModLoader::Fabric),
        ("neoforge", ModLoader::NeoForge),
        ("forge", ModLoader::Forge),
        ("quilt", ModLoader::Quilt),
    ] {
        if let Some(ver) = versions.get(k) {
            let opt = if ver.is_empty() || ver == "*" || ver == "latest" {
                None
            } else {
                Some(ver.clone())
            };
            return (loader, opt);
        }
    }
    (ModLoader::Fabric, None)
}

fn sanitize_slug(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-');
    if trimmed.is_empty() {
        "mod".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Refresh `index.toml` by hashing every `.pw.toml` metafile under `mods/`, `resourcepacks/`,
/// and `shaderpacks/`, and update `[index].hash` inside `pack.toml` if present.
pub fn refresh_packwiz_index(dir: &Path) -> Result<PackwizIndexToml> {
    let mut files = Vec::new();

    for folder in ["mods", "resourcepacks", "shaderpacks"] {
        let sub = dir.join(folder);
        if !sub.is_dir() {
            continue;
        }
        let mut entries: Vec<_> = std::fs::read_dir(&sub)?
            .flatten()
            .filter(|e| {
                e.path().is_file()
                    && e.file_name()
                        .to_string_lossy()
                        .ends_with(".pw.toml")
            })
            .collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let bytes = std::fs::read(entry.path())?;
            let hash = sha256_hex(&bytes);
            let rel = format!("{folder}/{}", entry.file_name().to_string_lossy());
            files.push(PackwizIndexEntry {
                file: rel,
                hash,
                metafile: true,
                preserve: false,
            });
        }
    }

    let index = PackwizIndexToml {
        hash_format: "sha256".to_string(),
        files,
    };
    let index_raw = toml::to_string_pretty(&index)?;
    let index_path = dir.join(INDEX_FILENAME);
    std::fs::write(&index_path, &index_raw)?;
    let index_hash = sha256_hex(index_raw.as_bytes());

    let pack_path = PackManifest::path_in(dir);
    if pack_path.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&pack_path) {
            if let Ok(mut pw) = toml::from_str::<PackwizPackToml>(&raw) {
                pw.index.file = INDEX_FILENAME.to_string();
                pw.index.hash_format = "sha256".to_string();
                pw.index.hash = index_hash;
                let updated = toml::to_string_pretty(&pw)?;
                std::fs::write(&pack_path, updated)?;
            }
        }
    }

    Ok(index)
}

/// Write a `packwiz` `<slug>.pw.toml` metafile for a resourcepack or shaderpack and refresh `index.toml`.
#[allow(clippy::too_many_arguments)]
pub fn write_packwiz_asset_metafile(
    dir: &Path,
    folder: &str,
    slug: &str,
    name: &str,
    filename: &str,
    url: &str,
    sha256: &str,
    project_id: &str,
    version_id: &str,
) -> Result<String> {
    let target_dir = dir.join(folder);
    std::fs::create_dir_all(&target_dir)?;
    let safe_slug = sanitize_slug(slug);
    let pw_file = PackwizModToml {
        name: name.to_string(),
        filename: filename.to_string(),
        side: "client".to_string(),
        download: PackwizDownload {
            url: url.to_string(),
            hash_format: "sha256".to_string(),
            hash: sha256.to_string(),
            mode: None,
        },
        update: Some(PackwizUpdate {
            modrinth: Some(PackwizModrinthUpdate {
                mod_id: project_id.to_string(),
                version: version_id.to_string(),
            }),
            curseforge: None,
        }),
    };
    let rel = format!("{folder}/{safe_slug}.pw.toml");
    std::fs::write(dir.join(&rel), toml::to_string_pretty(&pw_file)?)?;
    refresh_packwiz_index(dir)?;
    Ok(rel)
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

        // 1. Primary path: packwiz:1.1.0 `pack.toml` + `.studio/metadata.json` + `mods/*.pw.toml`
        if let Ok(pw) = toml::from_str::<PackwizPackToml>(&raw) {
            let mc_version = pw
                .versions
                .get("minecraft")
                .cloned()
                .unwrap_or_else(|| "1.21.1".to_string());
            let (loader, loader_version) = extract_loader_from_versions(&pw.versions);
            let studio = StudioMetadata::load_or_default(dir);

            let mut mods: Vec<PackModEntry> = Vec::new();
            let mut seen_slugs = std::collections::HashSet::new();

            for meta in studio.mods.values() {
                if !meta.is_root {
                    continue;
                }
                seen_slugs.insert(meta.slug.clone());
                mods.push(PackModEntry {
                    name: meta.name.clone(),
                    slug: meta.slug.clone(),
                    platform: meta.platform,
                    project_id: meta.project_id.clone(),
                    version_pin: meta.version_pin.clone(),
                    side: meta.side,
                    enabled: meta.enabled,
                    tags: meta.tags.clone(),
                    note: meta.note.clone(),
                });
            }

            // Include any externally-added `mods/*.pw.toml` not yet tracked in `.studio/metadata.json`
            let mods_dir = dir.join("mods");
            if mods_dir.is_dir() {
                if let Ok(entries) = std::fs::read_dir(&mods_dir) {
                    let mut pw_files: Vec<_> = entries
                        .flatten()
                        .filter(|e| e.file_name().to_string_lossy().ends_with(".pw.toml"))
                        .collect();
                    pw_files.sort_by_key(|e| e.file_name());
                    for entry in pw_files {
                        let fname = entry.file_name().to_string_lossy().to_string();
                        let slug = fname.trim_end_matches(".pw.toml").to_string();
                        if seen_slugs.contains(&slug) || studio.mods.contains_key(&slug) {
                            continue;
                        }
                        if let Ok(pw_raw) = std::fs::read_to_string(entry.path()) {
                            if let Ok(pw_mod) = toml::from_str::<PackwizModToml>(&pw_raw) {
                                let (platform, project_id) = match &pw_mod.update {
                                    Some(PackwizUpdate {
                                        modrinth: Some(mr),
                                        ..
                                    }) => (Platform::Modrinth, mr.mod_id.clone()),
                                    Some(PackwizUpdate {
                                        curseforge: Some(cf),
                                        ..
                                    }) => (Platform::CurseForge, cf.project_id.to_string()),
                                    _ => (Platform::Modrinth, slug.clone()),
                                };
                                let side = Side::from_str(&pw_mod.side).unwrap_or(Side::Both);
                                seen_slugs.insert(slug.clone());
                                mods.push(PackModEntry {
                                    name: pw_mod.name,
                                    slug,
                                    platform,
                                    project_id,
                                    version_pin: None,
                                    side,
                                    enabled: true,
                                    tags: Vec::new(),
                                    note: String::new(),
                                });
                            }
                        }
                    }
                }
            }

            return Ok(Self {
                name: pw.name,
                version: pw.version,
                author: pw.author,
                description: studio.description,
                mc_version,
                loader,
                loader_version,
                mods,
            });
        }

        // 2. Fallback path: legacy Modpack Studio `pack.toml`
        Ok(toml::from_str(&raw)?)
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;

        // Update `.studio/metadata.json` sidecar for app-specific fields
        let mut studio = StudioMetadata::load_or_default(dir);
        studio.description = self.description.clone();

        let root_slugs: std::collections::HashSet<String> =
            self.mods.iter().map(|m| m.slug.clone()).collect();

        // Demote previously-root entries removed from manifest.mods (keep if transitive dep)
        studio
            .mods
            .retain(|slug, meta| root_slugs.contains(slug) || !meta.required_by.is_empty());
        for (slug, meta) in studio.mods.iter_mut() {
            if !root_slugs.contains(slug) {
                meta.is_root = false;
            }
        }

        for m in &self.mods {
            let entry = studio
                .mods
                .entry(m.slug.clone())
                .or_insert_with(|| StudioModMeta {
                    name: m.name.clone(),
                    slug: m.slug.clone(),
                    platform: m.platform,
                    project_id: m.project_id.clone(),
                    version_pin: m.version_pin.clone(),
                    side: m.side,
                    enabled: m.enabled,
                    tags: m.tags.clone(),
                    note: m.note.clone(),
                    is_root: true,
                    version_id: String::new(),
                    version_number: String::new(),
                    filename: String::new(),
                    url: String::new(),
                    size: 0,
                    sha1: None,
                    sha256: None,
                    sha512: None,
                    required_by: Vec::new(),
                    license_id: None,
                    allow_mod_distribution: None,
                });
            entry.name = m.name.clone();
            entry.platform = m.platform;
            entry.project_id = m.project_id.clone();
            entry.version_pin = m.version_pin.clone();
            entry.side = m.side;
            entry.enabled = m.enabled;
            entry.tags = m.tags.clone();
            entry.note = m.note.clone();
            entry.is_root = true;
        }
        studio.save(dir)?;

        // Ensure `index.toml` exists and compute its SHA-256 hash
        let index_path = dir.join(INDEX_FILENAME);
        if !index_path.is_file() {
            refresh_packwiz_index(dir)?;
        }
        let index_bytes = std::fs::read(&index_path)?;
        let index_hash = sha256_hex(&index_bytes);

        let mut versions = BTreeMap::new();
        versions.insert("minecraft".to_string(), self.mc_version.clone());
        versions.insert(
            self.loader.as_str().to_string(),
            self.loader_version
                .clone()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| "latest".to_string()),
        );

        let pw = PackwizPackToml {
            name: self.name.clone(),
            author: self.author.clone(),
            version: self.version.clone(),
            pack_format: PACKWIZ_FORMAT.to_string(),
            index: PackwizIndexRef {
                file: INDEX_FILENAME.to_string(),
                hash_format: "sha256".to_string(),
                hash: index_hash,
            },
            versions,
        };
        let raw = toml::to_string_pretty(&pw)?;
        std::fs::write(Self::path_in(dir), raw)?;
        Ok(())
    }
}

impl PackLock {
    pub fn index_path_in(dir: &Path) -> PathBuf {
        dir.join(INDEX_FILENAME)
    }

    pub fn load_or_empty(dir: &Path, mc_version: &str, loader: ModLoader) -> Result<Self> {
        let index_path = Self::index_path_in(dir);
        if index_path.is_file() {
            let raw = std::fs::read_to_string(&index_path)?;
            let index: PackwizIndexToml = toml::from_str(&raw)?;
            let studio = StudioMetadata::load_or_default(dir);
            let mut locked_mods = Vec::new();

            for entry in &index.files {
                if !entry.metafile || !entry.file.starts_with("mods/") || !entry.file.ends_with(".pw.toml") {
                    continue;
                }
                let pw_path = dir.join(&entry.file);
                let Ok(pw_raw) = std::fs::read_to_string(&pw_path) else {
                    continue;
                };
                let Ok(pw_mod) = toml::from_str::<PackwizModToml>(&pw_raw) else {
                    continue;
                };
                let slug = pw_path
                    .file_name()
                    .map(|n| n.to_string_lossy().trim_end_matches(".pw.toml").to_string())
                    .unwrap_or_else(|| sanitize_slug(&pw_mod.name));

                let (platform, project_id, version_id) = match &pw_mod.update {
                    Some(PackwizUpdate {
                        modrinth: Some(mr),
                        ..
                    }) => (Platform::Modrinth, mr.mod_id.clone(), mr.version.clone()),
                    Some(PackwizUpdate {
                        curseforge: Some(cf),
                        ..
                    }) => (
                        Platform::CurseForge,
                        cf.project_id.to_string(),
                        cf.file_id.to_string(),
                    ),
                    _ => (Platform::Modrinth, slug.clone(), "unknown".to_string()),
                };

                let meta = studio.mods.get(&slug);
                let side = Side::from_str(&pw_mod.side).unwrap_or(Side::Both);
                let mut sha1 = meta.and_then(|m| m.sha1.clone());
                let mut sha256 = meta.and_then(|m| m.sha256.clone());
                let mut sha512 = meta.and_then(|m| m.sha512.clone());
                match pw_mod.download.hash_format.as_str() {
                    "sha256" if !pw_mod.download.hash.is_empty() => {
                        sha256 = Some(pw_mod.download.hash.clone())
                    }
                    "sha1" if !pw_mod.download.hash.is_empty() => {
                        sha1 = Some(pw_mod.download.hash.clone())
                    }
                    "sha512" if !pw_mod.download.hash.is_empty() => {
                        sha512 = Some(pw_mod.download.hash.clone())
                    }
                    _ => {}
                }

                locked_mods.push(LockedMod {
                    name: pw_mod.name,
                    slug,
                    platform,
                    project_id,
                    version_id: if version_id.is_empty() {
                        meta.map(|m| m.version_id.clone()).unwrap_or_default()
                    } else {
                        version_id
                    },
                    version_number: meta
                        .map(|m| m.version_number.clone())
                        .filter(|v| !v.is_empty())
                        .unwrap_or_else(|| "locked".to_string()),
                    side,
                    enabled: meta.map(|m| m.enabled).unwrap_or(true),
                    filename: pw_mod.filename,
                    url: pw_mod.download.url,
                    size: meta.map(|m| m.size).unwrap_or(0),
                    sha1,
                    sha256,
                    sha512,
                    required_by: meta.map(|m| m.required_by.clone()).unwrap_or_default(),
                });
            }

            return Ok(Self {
                mc_version: mc_version.to_string(),
                loader,
                locked_mods,
            });
        }

        // Legacy fallback: read old `pack.lock` if present
        let legacy_path = dir.join(LEGACY_LOCK_FILENAME);
        if legacy_path.is_file() {
            let raw = std::fs::read_to_string(&legacy_path)?;
            return Ok(toml::from_str(&raw)?);
        }

        Ok(Self {
            mc_version: mc_version.to_string(),
            loader,
            locked_mods: Vec::new(),
        })
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;
        let mods_dir = dir.join("mods");
        std::fs::create_dir_all(&mods_dir)?;

        let mut studio = StudioMetadata::load_or_default(dir);
        let mut expected_pw_files = std::collections::HashSet::new();

        for m in &self.locked_mods {
            let safe_slug = sanitize_slug(&m.slug);
            let pw_filename = format!("{safe_slug}.pw.toml");
            expected_pw_files.insert(pw_filename.clone());

            let (hash_format, hash) = if let Some(h) = &m.sha256 {
                ("sha256".to_string(), h.clone())
            } else if let Some(h) = &m.sha512 {
                ("sha512".to_string(), h.clone())
            } else if let Some(h) = &m.sha1 {
                ("sha1".to_string(), h.clone())
            } else {
                ("sha256".to_string(), String::new())
            };

            let update = match m.platform {
                Platform::Modrinth => Some(PackwizUpdate {
                    modrinth: Some(PackwizModrinthUpdate {
                        mod_id: m.project_id.clone(),
                        version: m.version_id.clone(),
                    }),
                    curseforge: None,
                }),
                Platform::CurseForge => match (
                    m.project_id.parse::<u64>(),
                    m.version_id.parse::<u64>(),
                ) {
                    (Ok(pid), Ok(fid)) => Some(PackwizUpdate {
                        modrinth: None,
                        curseforge: Some(PackwizCurseForgeUpdate {
                            project_id: pid,
                            file_id: fid,
                        }),
                    }),
                    _ => None,
                },
            };

            let pw_mod = PackwizModToml {
                name: m.name.clone(),
                filename: m.filename.clone(),
                side: m.side.to_string(),
                download: PackwizDownload {
                    url: m.url.clone(),
                    hash_format,
                    hash,
                    mode: if m.url.is_empty() && m.platform == Platform::CurseForge {
                        Some("metadata:curseforge".to_string())
                    } else {
                        None
                    },
                },
                update,
            };

            std::fs::write(mods_dir.join(&pw_filename), toml::to_string_pretty(&pw_mod)?)?;

            let meta = studio
                .mods
                .entry(safe_slug.clone())
                .or_insert_with(|| StudioModMeta {
                    name: m.name.clone(),
                    slug: safe_slug.clone(),
                    platform: m.platform,
                    project_id: m.project_id.clone(),
                    version_pin: None,
                    side: m.side,
                    enabled: m.enabled,
                    tags: Vec::new(),
                    note: String::new(),
                    is_root: m.required_by.is_empty(),
                    version_id: m.version_id.clone(),
                    version_number: m.version_number.clone(),
                    filename: m.filename.clone(),
                    url: m.url.clone(),
                    size: m.size,
                    sha1: m.sha1.clone(),
                    sha256: m.sha256.clone(),
                    sha512: m.sha512.clone(),
                    required_by: m.required_by.clone(),
                    license_id: None,
                    allow_mod_distribution: None,
                });
            meta.name = m.name.clone();
            meta.platform = m.platform;
            meta.project_id = m.project_id.clone();
            meta.side = m.side;
            meta.enabled = m.enabled;
            meta.version_id = m.version_id.clone();
            meta.version_number = m.version_number.clone();
            meta.filename = m.filename.clone();
            meta.url = m.url.clone();
            meta.size = m.size;
            meta.sha1 = m.sha1.clone();
            meta.sha256 = m.sha256.clone();
            meta.sha512 = m.sha512.clone();
            meta.required_by = m.required_by.clone();
        }

        // Remove stale `.pw.toml` metafiles in `mods/` that are no longer in `self.locked_mods`
        if let Ok(entries) = std::fs::read_dir(&mods_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.ends_with(".pw.toml") && !expected_pw_files.contains(&name) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }

        studio.save(dir)?;
        refresh_packwiz_index(dir)?;
        Ok(())
    }
}

/// Initialize a new `packwiz:1.1.0`-compatible `pack.toml`, `index.toml`, and `.studio/metadata.json` in `dir`.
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
    fn init_and_roundtrip_packwiz_manifest_and_index() {
        let dir = tempdir().unwrap();
        let mut manifest = init_pack(dir.path(), "My Test Pack", "1.21.1", ModLoader::Fabric).unwrap();
        manifest.mods.push(PackModEntry {
            name: "Sodium".to_string(),
            slug: "sodium".to_string(),
            platform: Platform::Modrinth,
            project_id: "AANobbMI".to_string(),
            version_pin: Some("0.6.0".to_string()),
            side: Side::Client,
            enabled: true,
            tags: vec!["performance".to_string()],
            note: "Core renderer".to_string(),
        });
        manifest.save(dir.path()).unwrap();

        let mut lock = PackLock::load_or_empty(dir.path(), "1.21.1", ModLoader::Fabric).unwrap();
        lock.locked_mods.push(LockedMod {
            name: "Sodium".to_string(),
            slug: "sodium".to_string(),
            platform: Platform::Modrinth,
            project_id: "AANobbMI".to_string(),
            version_id: "ver123".to_string(),
            version_number: "0.6.0".to_string(),
            side: Side::Client,
            enabled: true,
            filename: "sodium-fabric-0.6.0.jar".to_string(),
            url: "https://cdn.modrinth.com/data/AANobbMI/versions/ver123/sodium-fabric-0.6.0.jar"
                .to_string(),
            size: 123456,
            sha1: Some("aabbcc".to_string()),
            sha256: Some("ddeeff".to_string()),
            sha512: None,
            required_by: Vec::new(),
        });
        lock.save(dir.path()).unwrap();

        // Verify strict packwiz files on disk
        let pack_raw = std::fs::read_to_string(dir.path().join("pack.toml")).unwrap();
        assert!(pack_raw.contains("pack-format = \"packwiz:1.1.0\""));
        assert!(pack_raw.contains("file = \"index.toml\""));
        assert!(pack_raw.contains("hash-format = \"sha256\""));
        assert!(pack_raw.contains("minecraft = \"1.21.1\""));
        assert!(dir.path().join("index.toml").is_file());
        assert!(dir.path().join("mods/sodium.pw.toml").is_file());
        assert!(dir.path().join(".studio/metadata.json").is_file());
        assert!(!dir.path().join("pack.lock").exists());

        // Verify pack.toml index hash matches sha256(index.toml)
        let pw: PackwizPackToml = toml::from_str(&pack_raw).unwrap();
        let index_bytes = std::fs::read(dir.path().join("index.toml")).unwrap();
        assert_eq!(pw.index.hash, sha256_hex(&index_bytes));

        // Verify roundtrip load
        let loaded = PackManifest::load(dir.path()).unwrap();
        assert_eq!(loaded.name, "My Test Pack");
        assert_eq!(loaded.mods.len(), 1);
        assert_eq!(loaded.mods[0].tags, vec!["performance"]);
        assert_eq!(loaded.mods[0].version_pin.as_deref(), Some("0.6.0"));

        let loaded_lock = PackLock::load_or_empty(dir.path(), "1.21.1", ModLoader::Fabric).unwrap();
        assert_eq!(loaded_lock.locked_mods.len(), 1);
        assert_eq!(loaded_lock.locked_mods[0].sha256.as_deref(), Some("ddeeff"));
    }
}
