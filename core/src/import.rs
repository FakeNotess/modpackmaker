use crate::error::{CoreError, Result};
use crate::manifest::{LockedMod, PackLock, PackManifest, PackModEntry};
use crate::model::{ModLoader, Platform, Side};
use crate::sync::sync_mods_dir;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportOutcome {
    pub workspace_path: String,
    pub pack_name: String,
    pub mod_count: usize,
    pub override_files: usize,
}

/// Import an existing Modrinth `.mrpack` or CurseForge `.zip` modpack into `target_dir`,
/// creating `pack.toml` + `pack.lock`, extracting `overrides/`, and downloading Modrinth jars.
pub async fn import_modpack_archive(
    archive_path: &Path,
    target_dir: &Path,
) -> Result<ImportOutcome> {
    if !archive_path.is_file() {
        return Err(CoreError::Other(format!(
            "Archive not found: {}",
            archive_path.display()
        )));
    }
    std::fs::create_dir_all(target_dir)?;
    let file = std::fs::File::open(archive_path)?;
    let mut zip = ZipArchive::new(file)
        .map_err(|e| CoreError::Other(format!("Invalid zip archive: {e}")))?;

    let has_mrpack = zip.by_name("modrinth.index.json").is_ok();
    let has_cf = zip.by_name("manifest.json").is_ok();
    let has_mmc = zip.by_name("mmc-pack.json").is_ok();

    if has_mrpack {
        import_mrpack(&mut zip, target_dir).await
    } else if has_cf {
        import_curseforge_zip(&mut zip, target_dir)
    } else if has_mmc {
        import_multimc_zip(&mut zip, target_dir)
    } else {
        Err(CoreError::Other(
            "Archive is not a valid .mrpack, CurseForge .zip, or MultiMC/Prism .zip (missing modrinth.index.json, manifest.json, or mmc-pack.json)."
                .to_string(),
        ))
    }
}

async fn import_mrpack(
    zip: &mut ZipArchive<std::fs::File>,
    target_dir: &Path,
) -> Result<ImportOutcome> {
    let mut index_str = String::new();
    zip.by_name("modrinth.index.json")
        .map_err(|e| CoreError::Other(e.to_string()))?
        .read_to_string(&mut index_str)?;

    let idx: serde_json::Value = serde_json::from_str(&index_str)?;
    let name = idx
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Imported Pack")
        .to_string();
    let version = idx
        .get("versionId")
        .and_then(|v| v.as_str())
        .unwrap_or("0.1.0")
        .to_string();

    let deps = idx.get("dependencies");
    let mc_version = deps
        .and_then(|d| d.get("minecraft"))
        .and_then(|v| v.as_str())
        .unwrap_or("1.21.1")
        .to_string();

    let (loader, loader_version) = if let Some(v) = deps.and_then(|d| d.get("fabric-loader")).and_then(|v| v.as_str()) {
        (ModLoader::Fabric, Some(v.to_string()))
    } else if let Some(v) = deps.and_then(|d| d.get("neoforge")).and_then(|v| v.as_str()) {
        (ModLoader::NeoForge, Some(v.to_string()))
    } else if let Some(v) = deps.and_then(|d| d.get("quilt-loader")).and_then(|v| v.as_str()) {
        (ModLoader::Quilt, Some(v.to_string()))
    } else if let Some(v) = deps.and_then(|d| d.get("forge")).and_then(|v| v.as_str()) {
        (ModLoader::Forge, Some(v.to_string()))
    } else {
        (ModLoader::Fabric, None)
    };

    let mut manifest = PackManifest {
        name: name.clone(),
        version,
        author: String::new(),
        description: String::new(),
        mc_version: mc_version.clone(),
        loader,
        loader_version,
        mods: Vec::new(),
    };
    let mut lock = PackLock {
        mc_version,
        loader,
        locked_mods: Vec::new(),
    };

    if let Some(files) = idx.get("files").and_then(|f| f.as_array()) {
        for f in files {
            let path = f.get("path").and_then(|v| v.as_str()).unwrap_or("");
            if !path.starts_with("mods/") {
                continue;
            }
            let filename = path.trim_start_matches("mods/").to_string();
            let slug = filename.trim_end_matches(".jar").to_string();
            let sha1 = f
                .get("hashes")
                .and_then(|h| h.get("sha1"))
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            let sha512 = f
                .get("hashes")
                .and_then(|h| h.get("sha512"))
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            let url = f
                .get("downloads")
                .and_then(|d| d.as_array())
                .and_then(|a| a.first())
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let size = f.get("fileSize").and_then(|v| v.as_u64()).unwrap_or(0);

            let client_env = f.get("env").and_then(|e| e.get("client")).and_then(|v| v.as_str());
            let server_env = f.get("env").and_then(|e| e.get("server")).and_then(|v| v.as_str());
            let side = match (client_env, server_env) {
                (Some("required"), Some("unsupported")) => Side::Client,
                (Some("unsupported"), Some("required")) => Side::Server,
                _ => Side::Both,
            };

            let project_id = sha1.clone().unwrap_or_else(|| slug.clone());
            manifest.mods.push(PackModEntry {
                name: slug.clone(),
                slug: slug.clone(),
                platform: Platform::Modrinth,
                project_id: project_id.clone(),
                version_pin: None,
                side,
                enabled: true,
                tags: Vec::new(),
                note: String::new(),
            });
            lock.locked_mods.push(LockedMod {
                name: slug.clone(),
                slug,
                platform: Platform::Modrinth,
                project_id,
                version_id: "imported".to_string(),
                version_number: "imported".to_string(),
                side,
                enabled: true,
                filename,
                url,
                size,
                sha1,
                sha256: None,
                sha512,
                required_by: Vec::new(),
            });
        }
    }

    let override_files = extract_overrides(zip, "overrides/", target_dir)?;
    manifest.save(target_dir)?;
    lock.save(target_dir)?;
    let _ = sync_mods_dir(target_dir, &lock).await;

    Ok(ImportOutcome {
        workspace_path: target_dir.display().to_string(),
        pack_name: name,
        mod_count: lock.locked_mods.len(),
        override_files,
    })
}

fn import_curseforge_zip(
    zip: &mut ZipArchive<std::fs::File>,
    target_dir: &Path,
) -> Result<ImportOutcome> {
    let mut manifest_str = String::new();
    zip.by_name("manifest.json")
        .map_err(|e| CoreError::Other(e.to_string()))?
        .read_to_string(&mut manifest_str)?;

    let cf: serde_json::Value = serde_json::from_str(&manifest_str)?;
    let name = cf
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Imported CurseForge Pack")
        .to_string();
    let version = cf
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("0.1.0")
        .to_string();
    let author = cf
        .get("author")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mc_version = cf
        .get("minecraft")
        .and_then(|m| m.get("version"))
        .and_then(|v| v.as_str())
        .unwrap_or("1.20.1")
        .to_string();

    let loader_id = cf
        .get("minecraft")
        .and_then(|m| m.get("modLoaders"))
        .and_then(|a| a.as_array())
        .and_then(|a| a.first())
        .and_then(|l| l.get("id"))
        .and_then(|v| v.as_str())
        .unwrap_or("forge")
        .to_ascii_lowercase();

    let loader = if loader_id.contains("neoforge") {
        ModLoader::NeoForge
    } else if loader_id.contains("fabric") {
        ModLoader::Fabric
    } else if loader_id.contains("quilt") {
        ModLoader::Quilt
    } else {
        ModLoader::Forge
    };

    let overrides_prefix = format!(
        "{}/",
        cf.get("overrides")
            .and_then(|v| v.as_str())
            .unwrap_or("overrides")
            .trim_end_matches('/')
    );

    let mut manifest = PackManifest {
        name: name.clone(),
        version,
        author,
        description: String::new(),
        mc_version: mc_version.clone(),
        loader,
        loader_version: None,
        mods: Vec::new(),
    };
    let lock = PackLock {
        mc_version,
        loader,
        locked_mods: Vec::new(),
    };

    if let Some(files) = cf.get("files").and_then(|f| f.as_array()) {
        for f in files {
            if let Some(pid) = f.get("projectID").and_then(|v| v.as_u64()) {
                let id_str = pid.to_string();
                manifest.mods.push(PackModEntry {
                    name: format!("CurseForge #{pid}"),
                    slug: id_str.clone(),
                    platform: Platform::CurseForge,
                    project_id: id_str,
                    version_pin: f
                        .get("fileID")
                        .and_then(|v| v.as_u64())
                        .map(|fid| fid.to_string()),
                    side: Side::Both,
                    enabled: true,
                    tags: Vec::new(),
                    note: String::new(),
                });
            }
        }
    }

    let override_files = extract_overrides(zip, &overrides_prefix, target_dir)?;
    manifest.save(target_dir)?;
    lock.save(target_dir)?;

    Ok(ImportOutcome {
        workspace_path: target_dir.display().to_string(),
        pack_name: name,
        mod_count: manifest.mods.len(),
        override_files,
    })
}

fn import_multimc_zip(
    zip: &mut ZipArchive<std::fs::File>,
    target_dir: &Path,
) -> Result<ImportOutcome> {
    let mut mmc_str = String::new();
    zip.by_name("mmc-pack.json")
        .map_err(|e| CoreError::Other(e.to_string()))?
        .read_to_string(&mut mmc_str)?;
    let mmc: serde_json::Value = serde_json::from_str(&mmc_str)?;

    let mut mc_version = "1.21.1".to_string();
    let mut loader = ModLoader::Fabric;
    let mut loader_version: Option<String> = None;

    if let Some(comps) = mmc.get("components").and_then(|c| c.as_array()) {
        for comp in comps {
            let uid = comp.get("uid").and_then(|u| u.as_str()).unwrap_or("");
            let ver = comp.get("version").and_then(|v| v.as_str()).map(ToString::to_string);
            match uid {
                "net.minecraft" => {
                    if let Some(v) = ver {
                        mc_version = v;
                    }
                }
                "net.fabricmc.fabric-loader" => {
                    loader = ModLoader::Fabric;
                    loader_version = ver;
                }
                "net.neoforged" => {
                    loader = ModLoader::NeoForge;
                    loader_version = ver;
                }
                "net.minecraftforge" => {
                    loader = ModLoader::Forge;
                    loader_version = ver;
                }
                "org.quiltmc.quilt-loader" => {
                    loader = ModLoader::Quilt;
                    loader_version = ver;
                }
                _ => {}
            }
        }
    }

    let mut name = "Imported MultiMC Instance".to_string();
    if let Ok(mut cfg_entry) = zip.by_name("instance.cfg") {
        let mut cfg_str = String::new();
        if cfg_entry.read_to_string(&mut cfg_str).is_ok() {
            let _ = std::fs::write(target_dir.join("instance.cfg"), &cfg_str);
            for line in cfg_str.lines() {
                if let Some(v) = line.strip_prefix("name=") {
                    if !v.trim().is_empty() {
                        name = v.trim().to_string();
                    }
                }
            }
        }
    }

    let mut override_files = extract_overrides(zip, ".minecraft/", target_dir)?;
    override_files += extract_overrides(zip, "minecraft/", target_dir)?;

    let manifest = PackManifest {
        name: name.clone(),
        version: "0.1.0".to_string(),
        author: String::new(),
        description: String::new(),
        mc_version: mc_version.clone(),
        loader,
        loader_version,
        mods: Vec::new(),
    };
    let lock = PackLock {
        mc_version,
        loader,
        locked_mods: Vec::new(),
    };
    if !PackManifest::path_in(target_dir).is_file() {
        manifest.save(target_dir)?;
        lock.save(target_dir)?;
    }

    let mod_count = std::fs::read_dir(target_dir.join("mods"))
        .ok()
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().ends_with(".jar"))
                .count()
        })
        .unwrap_or(0);

    Ok(ImportOutcome {
        workspace_path: target_dir.display().to_string(),
        pack_name: name,
        mod_count,
        override_files,
    })
}

fn extract_overrides(
    zip: &mut ZipArchive<std::fs::File>,
    prefix: &str,
    target_dir: &Path,
) -> Result<usize> {
    let mut count = 0usize;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| CoreError::Other(e.to_string()))?;
        let name = entry.name().replace('\\', "/");
        if !name.starts_with(prefix) || entry.is_dir() {
            continue;
        }
        let rel = name.trim_start_matches(prefix);
        if rel.is_empty() || rel.contains("..") {
            continue;
        }
        let dst = target_dir.join(rel);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        std::fs::write(dst, bytes)?;
        count += 1;
    }
    Ok(count)
}
