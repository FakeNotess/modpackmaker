use crate::cache_db::CacheIndex;
use crate::error::Result;
use crate::manifest::{init_pack, sha256_hex, LockedMod, PackLock, PackManifest, PackModEntry};
use crate::model::{ModLoader, Platform, Side};
use crate::modrinth::ModrinthClient;
use serde::{Deserialize, Serialize};
use sha1::{Digest as _, Sha1};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdoptOutcome {
    pub adopted_count: usize,
    pub unrecognized_files: Vec<String>,
}

/// Scan `<workspace>/mods/` for `.jar` and `.jar.disabled` files, identify them via Modrinth
/// SHA-1 lookup, and generate or update `pack.toml` and `pack.lock` non-destructively.
pub async fn adopt_workspace(
    workspace_dir: &Path,
    name: &str,
    mc_version: &str,
    loader: ModLoader,
) -> Result<AdoptOutcome> {
    let mut manifest = match PackManifest::load(workspace_dir) {
        Ok(m) => m,
        Err(_) => init_pack(workspace_dir, name, mc_version, loader)?,
    };
    let mut lock =
        PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)?;

    let mods_dir = workspace_dir.join("mods");
    if !mods_dir.is_dir() {
        return Ok(AdoptOutcome {
            adopted_count: 0,
            unrecognized_files: Vec::new(),
        });
    }

    // Collect (sha1, sha256, filename, enabled, size)
    let mut scanned: Vec<(String, String, String, bool, u64)> = Vec::new();
    for entry in std::fs::read_dir(&mods_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let raw_name = entry.file_name().to_string_lossy().to_string();
        let (enabled, base_filename) = if let Some(stripped) = raw_name.strip_suffix(".disabled") {
            if !stripped.ends_with(".jar") {
                continue;
            }
            (false, stripped.to_string())
        } else if raw_name.ends_with(".jar") {
            (true, raw_name)
        } else {
            continue;
        };

        let bytes = std::fs::read(&path)?;
        let size = bytes.len() as u64;
        let digest = Sha1::digest(&bytes);
        let sha1: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        let sha256 = sha256_hex(&bytes);
        scanned.push((sha1, sha256, base_filename, enabled, size));
    }

    let hashes: Vec<String> = scanned.iter().map(|(h, _, _, _, _)| h.clone()).collect();
    let client = ModrinthClient::new();
    let versions_by_hash = client.get_versions_by_hashes(&hashes).await?;

    let project_ids: Vec<String> = versions_by_hash
        .values()
        .map(|v| v.project_id.clone())
        .collect();
    let projects = client.get_projects(&project_ids).await?;
    let proj_map: HashMap<String, _> = projects.into_iter().map(|p| (p.id.clone(), p)).collect();

    let cache_idx = CacheIndex::open_default();
    let mut adopted_count = 0usize;
    let mut unrecognized_files = Vec::new();

    for (sha1, sha256, filename, enabled, size) in scanned {
        if let Some(ver) = versions_by_hash.get(&sha1) {
            let proj = proj_map.get(&ver.project_id);
            let name = proj
                .map(|p| p.name.clone())
                .unwrap_or_else(|| ver.project_id.clone());
            let slug = proj
                .map(|p| p.slug.clone())
                .unwrap_or_else(|| ver.project_id.clone());

            if let Some(idx) = &cache_idx {
                let _ = idx.record_artifact(
                    &sha1,
                    &sha256,
                    &filename,
                    &ver.project_id,
                    "modrinth",
                    size,
                );
                let jar_path = if enabled {
                    mods_dir.join(&filename)
                } else {
                    mods_dir.join(format!("{filename}.disabled"))
                };
                let _ = idx.index_jar_packages(
                    &jar_path,
                    &slug,
                    &name,
                    &format!("mods/{slug}.pw.toml"),
                );
            }

            if !manifest.mods.iter().any(|m| m.project_id == ver.project_id) {
                manifest.mods.push(PackModEntry {
                    name: name.clone(),
                    slug: slug.clone(),
                    platform: Platform::Modrinth,
                    project_id: ver.project_id.clone(),
                    version_pin: None,
                    side: Side::Both,
                    enabled,
                    tags: Vec::new(),
                    note: String::new(),
                });
            }

            if !lock
                .locked_mods
                .iter()
                .any(|m| m.project_id == ver.project_id)
            {
                let file = ver
                    .files
                    .iter()
                    .find(|f| f.sha1.as_deref() == Some(&sha1))
                    .or_else(|| ver.files.first());

                lock.locked_mods.push(LockedMod {
                    name,
                    slug,
                    platform: Platform::Modrinth,
                    project_id: ver.project_id.clone(),
                    version_id: ver.id.clone(),
                    version_number: ver.version_number.clone(),
                    side: Side::Both,
                    enabled,
                    filename,
                    url: file.map(|f| f.url.clone()).unwrap_or_default(),
                    size,
                    sha1: Some(sha1),
                    sha256: Some(sha256),
                    sha512: file.and_then(|f| f.sha512.clone()),
                    required_by: Vec::new(),
                });
                adopted_count += 1;
            }
        } else {
            unrecognized_files.push(filename);
        }
    }

    manifest.save(workspace_dir)?;
    lock.save(workspace_dir)?;

    Ok(AdoptOutcome {
        adopted_count,
        unrecognized_files,
    })
}
