use crate::cache_db::CacheIndex;
use crate::curseforge::CurseForgeClient;
use crate::error::{CoreError, Result};
use crate::manifest::{
    sha256_hex, write_packwiz_asset_metafile, LockedMod, PackLock, PackManifest, PackModEntry,
    StudioMetadata,
};
use crate::model::{DependencyKind, Platform, ProjectVersion, Side};
use crate::modrinth::ModrinthClient;
use reqwest::Client;
use sha1::{Digest as _, Sha1};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Summary of an `add_mod` operation.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AddModOutcome {
    pub added: Vec<LockedMod>,
    pub skipped_existing: Vec<String>,
}

/// Preview or result of updating a mod.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ModUpdateItem {
    pub name: String,
    pub slug: String,
    pub from_version: String,
    pub to_version: String,
    pub pinned: bool,
}

/// Check for updates (or apply them when `dry_run == false`) for all Modrinth mods in `pack.toml`.
pub async fn update_all_mods(workspace_dir: &Path, dry_run: bool) -> Result<Vec<ModUpdateItem>> {
    let manifest = PackManifest::load(workspace_dir)?;
    let mut lock =
        PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)?;
    let client = ModrinthClient::new();

    let mut updates = Vec::new();
    let mut snapshot_taken = false;

    for entry in &manifest.mods {
        if entry.platform != Platform::Modrinth || !entry.enabled {
            continue;
        }
        let Some(locked) = lock
            .locked_mods
            .iter_mut()
            .find(|m| m.project_id == entry.project_id)
        else {
            continue;
        };

        if entry.version_pin.is_some() {
            updates.push(ModUpdateItem {
                name: entry.name.clone(),
                slug: entry.slug.clone(),
                from_version: locked.version_number.clone(),
                to_version: locked.version_number.clone(),
                pinned: true,
            });
            continue;
        }

        let versions = client
            .get_versions(
                &entry.project_id,
                Some(&manifest.mc_version),
                Some(manifest.loader),
            )
            .await?;
        let Some(latest) = versions.first() else {
            continue;
        };
        if latest.id == locked.version_id {
            continue;
        }
        let Some(file) = latest
            .files
            .iter()
            .find(|f| f.primary)
            .or_else(|| latest.files.first())
        else {
            continue;
        };

        updates.push(ModUpdateItem {
            name: entry.name.clone(),
            slug: entry.slug.clone(),
            from_version: locked.version_number.clone(),
            to_version: latest.version_number.clone(),
            pinned: false,
        });

        if !dry_run {
            if !snapshot_taken {
                let _ = crate::snapshot::create_snapshot(workspace_dir, "pre_update");
                snapshot_taken = true;
            }
            // Remove old jar so sync downloads the new one cleanly
            let old_jar = workspace_dir.join("mods").join(&locked.filename);
            if old_jar.exists() {
                let _ = std::fs::remove_file(old_jar);
            }
            locked.version_id = latest.id.clone();
            locked.version_number = latest.version_number.clone();
            locked.filename = file.filename.clone();
            locked.url = file.url.clone();
            locked.size = file.size;
            locked.sha1 = file.sha1.clone();
            locked.sha256 = None;
            locked.sha512 = file.sha512.clone();
        }
    }

    if !dry_run && snapshot_taken {
        lock.save(workspace_dir)?;
        sync_mods_dir(workspace_dir, &lock).await?;
    }

    Ok(updates)
}

/// Add a Modrinth mod (and its required transitive dependencies) to `pack.toml` + `pack.lock`,
/// then sync `.jar` files into `<workspace>/mods/`.
pub async fn add_modrinth_mod(
    workspace_dir: &Path,
    id_or_slug: &str,
    side: Side,
    version_pin: Option<&str>,
) -> Result<AddModOutcome> {
    let mut manifest = PackManifest::load(workspace_dir)?;
    let mut lock =
        PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)?;
    let client = ModrinthClient::new();

    let project = client.get_project(id_or_slug).await?;
    let mut added = Vec::new();
    let mut skipped_existing = Vec::new();
    let mut visited: HashSet<String> = HashSet::new();
    let mut license_updates: Vec<(String, String, Option<String>, Option<bool>)> = Vec::new();

    // Queue: (project_id, is_root, required_by_slug)
    let mut queue: Vec<(String, bool, Option<String>)> = vec![(project.id.clone(), true, None)];

    while let Some((proj_id, is_root, required_by)) = queue.pop() {
        if !visited.insert(proj_id.clone()) {
            continue;
        }

        let proj = if proj_id == project.id {
            project.clone()
        } else {
            client.get_project(&proj_id).await?
        };
        license_updates.push((
            proj.slug.clone(),
            proj.id.clone(),
            proj.license_id.clone(),
            proj.allow_mod_distribution,
        ));

        // Ensure manifest entry exists for root mod (and track required_by on lock)
        if is_root && !manifest.mods.iter().any(|m| m.project_id == proj.id) {
            manifest.mods.push(PackModEntry {
                name: proj.name.clone(),
                slug: proj.slug.clone(),
                platform: Platform::Modrinth,
                project_id: proj.id.clone(),
                version_pin: version_pin.map(ToString::to_string),
                side,
                enabled: true,
                tags: Vec::new(),
                note: String::new(),
            });
        }

        if let Some(existing) = lock.locked_mods.iter_mut().find(|m| m.project_id == proj.id) {
            if let Some(parent) = &required_by {
                if !existing.required_by.contains(parent) {
                    existing.required_by.push(parent.clone());
                }
            }
            skipped_existing.push(proj.slug.clone());
            continue;
        }

        let versions = client
            .get_versions(&proj.id, Some(&manifest.mc_version), Some(manifest.loader))
            .await?;

        let chosen = pick_version(&versions, if is_root { version_pin } else { None })
            .ok_or_else(|| CoreError::NoCompatibleVersion {
                mod_id: proj.slug.clone(),
                mc_version: manifest.mc_version.clone(),
                loader: manifest.loader.to_string(),
            })?;

        let file = chosen
            .files
            .iter()
            .find(|f| f.primary)
            .or_else(|| chosen.files.first())
            .ok_or_else(|| {
                CoreError::Other(format!("Version {} has no downloadable files", chosen.id))
            })?;

        for dep in &chosen.dependencies {
            if dep.kind == DependencyKind::Required {
                if let Some(dep_proj_id) = &dep.project_id {
                    queue.push((dep_proj_id.clone(), false, Some(proj.slug.clone())));
                }
            }
        }

        let locked = LockedMod {
            name: proj.name,
            slug: proj.slug,
            platform: Platform::Modrinth,
            project_id: proj.id,
            version_id: chosen.id.clone(),
            version_number: chosen.version_number.clone(),
            side: if is_root { side } else { Side::Both },
            enabled: true,
            filename: file.filename.clone(),
            url: file.url.clone(),
            size: file.size,
            sha1: file.sha1.clone(),
            sha256: None,
            sha512: file.sha512.clone(),
            required_by: required_by.into_iter().collect(),
        };

        added.push(locked.clone());
        lock.locked_mods.push(locked);
    }

    manifest.save(workspace_dir)?;
    lock.save(workspace_dir)?;
    record_license_metadata(workspace_dir, "modrinth", &license_updates);
    sync_mods_dir(workspace_dir, &lock).await?;

    Ok(AddModOutcome {
        added,
        skipped_existing,
    })
}

fn pick_version<'a>(
    versions: &'a [ProjectVersion],
    pin: Option<&str>,
) -> Option<&'a ProjectVersion> {
    if let Some(pinned) = pin {
        return versions
            .iter()
            .find(|v| v.version_number == pinned || v.id == pinned);
    }
    versions.first()
}

/// Check whether removing `id_or_slug` would remove a mod whose JAR contains `worldgen/` or
/// `dimension/` data entries (warning that existing saves may fail with datapack errors).
pub fn check_mod_removal_warnings(workspace_dir: &Path, id_or_slug: &str) -> Vec<String> {
    let mut warnings = Vec::new();
    let Ok(manifest) = PackManifest::load(workspace_dir) else {
        return warnings;
    };
    let Ok(lock) = PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)
    else {
        return warnings;
    };
    let mods_dir = workspace_dir.join("mods");
    for m in lock
        .locked_mods
        .iter()
        .filter(|m| m.project_id == id_or_slug || m.slug == id_or_slug)
    {
        let jar = mods_dir.join(&m.filename);
        let disabled = mods_dir.join(format!("{}.disabled", m.filename));
        let target = if jar.is_file() {
            Some(jar)
        } else if disabled.is_file() {
            Some(disabled)
        } else {
            None
        };
        if let Some(p) = target {
            if crate::jar_index::jar_contains_worldgen_or_dimension(&p) {
                warnings.push(format!(
                    "`{}` ({}) contains worldgen/dimension data. Existing test worlds may fail to load with \"errors in currently selected datapacks\" if you remove it.",
                    m.name, m.filename
                ));
            }
        }
    }
    warnings
}

/// Remove a mod from `pack.toml`, `pack.lock`, and `<workspace>/mods/`.
pub fn remove_mod(workspace_dir: &Path, id_or_slug: &str) -> Result<bool> {
    let mut manifest = PackManifest::load(workspace_dir)?;
    let mut lock =
        PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)?;

    let prev_len = manifest.mods.len();
    manifest
        .mods
        .retain(|m| m.project_id != id_or_slug && m.slug != id_or_slug);

    let mut removed_files = Vec::new();
    lock.locked_mods.retain(|m| {
        let matches = m.project_id == id_or_slug || m.slug == id_or_slug;
        if matches {
            removed_files.push(m.filename.clone());
        }
        !matches
    });

    let mods_dir = workspace_dir.join("mods");
    for filename in removed_files {
        let jar = mods_dir.join(&filename);
        let disabled = mods_dir.join(format!("{filename}.disabled"));
        if jar.exists() {
            std::fs::remove_file(jar)?;
        }
        if disabled.exists() {
            std::fs::remove_file(disabled)?;
        }
    }

    manifest.save(workspace_dir)?;
    lock.save(workspace_dir)?;
    Ok(manifest.mods.len() < prev_len)
}

/// Toggle a mod between enabled (`.jar`) and disabled (`.jar.disabled`) in `mods/` and `pack.toml`/`pack.lock`.
pub fn toggle_mod(workspace_dir: &Path, id_or_slug: &str, enabled: bool) -> Result<bool> {
    let mut manifest = PackManifest::load(workspace_dir)?;
    let mut lock =
        PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)?;

    let mut changed = false;
    for m in &mut manifest.mods {
        if m.project_id == id_or_slug || m.slug == id_or_slug {
            m.enabled = enabled;
            changed = true;
        }
    }

    let mods_dir = workspace_dir.join("mods");
    for m in &mut lock.locked_mods {
        if m.project_id == id_or_slug || m.slug == id_or_slug {
            m.enabled = enabled;
            let active_path = mods_dir.join(&m.filename);
            let disabled_path = mods_dir.join(format!("{}.disabled", m.filename));
            if enabled && disabled_path.exists() {
                std::fs::rename(&disabled_path, &active_path)?;
            } else if !enabled && active_path.exists() {
                std::fs::rename(&active_path, &disabled_path)?;
            }
            changed = true;
        }
    }

    if changed {
        manifest.save(workspace_dir)?;
        lock.save(workspace_dir)?;
    }
    Ok(changed)
}

/// Pin or unpin a mod's version in `pack.toml`.
pub fn set_mod_pin(workspace_dir: &Path, id_or_slug: &str, pin: Option<String>) -> Result<bool> {
    let mut manifest = PackManifest::load(workspace_dir)?;
    let mut changed = false;
    for m in &mut manifest.mods {
        if m.project_id == id_or_slug || m.slug == id_or_slug {
            m.version_pin = pin.clone();
            changed = true;
        }
    }
    if changed {
        manifest.save(workspace_dir)?;
    }
    Ok(changed)
}

/// Update a mod's custom tags and personal note in `pack.toml`.
pub fn set_mod_meta(
    workspace_dir: &Path,
    id_or_slug: &str,
    tags: Vec<String>,
    note: String,
) -> Result<bool> {
    let mut manifest = PackManifest::load(workspace_dir)?;
    let mut changed = false;
    for m in &mut manifest.mods {
        if m.project_id == id_or_slug || m.slug == id_or_slug {
            m.tags = tags.clone();
            m.note = note.clone();
            changed = true;
        }
    }
    if changed {
        manifest.save(workspace_dir)?;
    }
    Ok(changed)
}

/// Update a mod's execution side (`client`, `server`, or `both`) in `pack.toml` and `pack.lock`.
pub fn set_mod_side(workspace_dir: &Path, id_or_slug: &str, side: Side) -> Result<bool> {
    let mut manifest = PackManifest::load(workspace_dir)?;
    let mut lock =
        PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)?;
    let mut changed = false;

    for m in &mut manifest.mods {
        if m.project_id == id_or_slug || m.slug == id_or_slug {
            m.side = side;
            changed = true;
        }
    }
    for m in &mut lock.locked_mods {
        if m.project_id == id_or_slug || m.slug == id_or_slug {
            m.side = side;
            changed = true;
        }
    }

    if changed {
        manifest.save(workspace_dir)?;
        lock.save(workspace_dir)?;
    }
    Ok(changed)
}

/// Remove orphaned dependency libraries from `pack.lock` and `<workspace>/mods/`
/// (mods not listed as root entries in `pack.toml` and no longer required by any enabled root mod).
pub fn prune_orphan_mods(workspace_dir: &Path) -> Result<Vec<String>> {
    let manifest = PackManifest::load(workspace_dir)?;
    let mut lock =
        PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)?;

    let root_ids: HashSet<String> = manifest.mods.iter().map(|m| m.project_id.clone()).collect();
    let active_slugs: HashSet<String> = manifest
        .mods
        .iter()
        .filter(|m| m.enabled)
        .map(|m| m.slug.clone())
        .collect();

    let mut pruned_names = Vec::new();
    let mut pruned_files = Vec::new();

    lock.locked_mods.retain(|lm| {
        if root_ids.contains(&lm.project_id) {
            return true;
        }
        let still_needed = lm
            .required_by
            .iter()
            .any(|parent| active_slugs.contains(parent));
        if !still_needed {
            pruned_names.push(lm.name.clone());
            pruned_files.push(lm.filename.clone());
            false
        } else {
            true
        }
    });

    if !pruned_names.is_empty() {
        let _ = crate::snapshot::create_snapshot(workspace_dir, "pre_prune");
        let mods_dir = workspace_dir.join("mods");
        for filename in pruned_files {
            for candidate in [
                mods_dir.join(&filename),
                mods_dir.join(format!("{filename}.disabled")),
            ] {
                if candidate.exists() {
                    let _ = std::fs::remove_file(candidate);
                }
            }
        }
        lock.save(workspace_dir)?;
    }

    Ok(pruned_names)
}

/// Download any missing `.jar` files from `pack.lock` into `<workspace>/mods/` using a global
/// content-addressed `.jar` cache (hardlinking when possible) and verifying SHA-1 hashes.
pub async fn sync_mods_dir(workspace_dir: &Path, lock: &PackLock) -> Result<usize> {
    let mods_dir = workspace_dir.join("mods");
    tokio::fs::create_dir_all(&mods_dir).await?;
    let cache_dir = global_jar_cache_dir();
    if let Some(dir) = &cache_dir {
        let _ = tokio::fs::create_dir_all(dir).await;
    }

    let http = Client::builder()
        .user_agent(concat!("modpack-studio/", env!("CARGO_PKG_VERSION")))
        .build()?;

    let mut downloaded = 0usize;
    for entry in &lock.locked_mods {
        let target = if entry.enabled {
            mods_dir.join(&entry.filename)
        } else {
            mods_dir.join(format!("{}.disabled", entry.filename))
        };

        if target.exists() {
            if let Some(expected_sha256) = &entry.sha256 {
                if sha256_file(&target).await? == *expected_sha256 {
                    continue;
                }
            } else if let Some(expected_sha1) = &entry.sha1 {
                if sha1_file(&target).await? == *expected_sha1 {
                    continue;
                }
            } else {
                continue;
            }
        }

        // Check global content-addressed cache (by sha256 first, then sha1) before hitting the network
        if let Some(dir) = &cache_dir {
            if let Some(expected_sha256) = &entry.sha256 {
                let cached = dir.join(format!("{expected_sha256}.jar"));
                if cached.is_file() && sha256_file(&cached).await? == *expected_sha256 {
                    link_or_copy(&cached, &target)?;
                    continue;
                }
            }
            if let Some(expected_sha1) = &entry.sha1 {
                // Also resolve via SQLite dual-index if cached under sha256
                if let Some(idx) = crate::cache_db::CacheIndex::open_default() {
                    if let Ok(Some(art)) = idx.find_by_sha1(expected_sha1) {
                        let cached = dir.join(format!("{}.jar", art.sha256));
                        if cached.is_file() && sha256_file(&cached).await? == art.sha256 {
                            link_or_copy(&cached, &target)?;
                            continue;
                        }
                    }
                }
                let legacy_cached = dir.join(format!("{expected_sha1}.jar"));
                if legacy_cached.is_file() && sha1_file(&legacy_cached).await? == *expected_sha1 {
                    link_or_copy(&legacy_cached, &target)?;
                    continue;
                }
            }
        }

        let bytes = http
            .get(&entry.url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;

        let actual_sha1 = hex_sha1(&bytes);
        let actual_sha256 = sha256_hex(&bytes);
        if let Some(expected_sha256) = &entry.sha256 {
            if actual_sha256 != *expected_sha256 {
                return Err(CoreError::HashMismatch {
                    filename: entry.filename.clone(),
                    expected: expected_sha256.clone(),
                    actual: actual_sha256,
                });
            }
        } else if let Some(expected_sha1) = &entry.sha1 {
            if actual_sha1 != *expected_sha1 {
                return Err(CoreError::HashMismatch {
                    filename: entry.filename.clone(),
                    expected: expected_sha1.clone(),
                    actual: actual_sha1,
                });
            }
        }

        // Store in global content-addressed cache (keyed by sha256, dual-indexed with sha1 in SQLite),
        // then hardlink (with graceful copy fallback across filesystems/drives) to target.
        if let Some(dir) = &cache_dir {
            let cached = dir.join(format!("{actual_sha256}.jar"));
            if !cached.exists() {
                let _ = tokio::fs::write(&cached, &bytes).await;
            }
            if let Some(idx) = crate::cache_db::CacheIndex::open_default() {
                let _ = idx.record_artifact(
                    &actual_sha1,
                    &actual_sha256,
                    &entry.filename,
                    &entry.project_id,
                    &entry.platform.to_string(),
                    bytes.len() as u64,
                );
                let _ = idx.index_jar_packages(
                    &cached,
                    &entry.slug,
                    &entry.name,
                    &format!("mods/{}.pw.toml", entry.slug),
                );
            }
            if cached.is_file() && link_or_copy(&cached, &target).is_ok() {
                downloaded += 1;
                continue;
            }
        }

        tokio::fs::write(&target, &bytes).await?;
        downloaded += 1;
    }

    Ok(downloaded)
}

/// Add a CurseForge mod (and required dependencies) using `CURSEFORGE_API_KEY`.
pub async fn add_curseforge_mod(
    workspace_dir: &Path,
    mod_id: &str,
    side: Side,
) -> Result<AddModOutcome> {
    let client = CurseForgeClient::from_env().ok_or_else(|| {
        CoreError::Other(
            "CURSEFORGE_API_KEY environment variable is not set; cannot install CurseForge mods directly."
                .to_string(),
        )
    })?;

    let mut manifest = PackManifest::load(workspace_dir)?;
    let mut lock =
        PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)?;

    let project = client.get_mod(mod_id).await?;
    let versions = client
        .get_files(&project.id, Some(&manifest.mc_version), Some(manifest.loader))
        .await?;

    let chosen = versions
        .first()
        .ok_or_else(|| CoreError::NoCompatibleVersion {
            mod_id: project.slug.clone(),
            mc_version: manifest.mc_version.clone(),
            loader: manifest.loader.to_string(),
        })?;

    let file = chosen.files.first().ok_or_else(|| {
        CoreError::Other(format!(
            "`{}` disallows third-party downloads on CurseForge. Download manually from {}",
            project.name, project.url
        ))
    })?;

    if !manifest.mods.iter().any(|m| m.project_id == project.id) {
        manifest.mods.push(PackModEntry {
            name: project.name.clone(),
            slug: project.slug.clone(),
            platform: Platform::CurseForge,
            project_id: project.id.clone(),
            version_pin: None,
            side,
            enabled: true,
            tags: Vec::new(),
            note: String::new(),
        });
    }

    let cf_slug = project.slug.clone();
    let cf_id = project.id.clone();
    let cf_license = project.license_id.clone();
    let cf_allow_dist = project.allow_mod_distribution;

    let mut added = Vec::new();
    let mut skipped_existing = Vec::new();
    if lock.locked_mods.iter().any(|m| m.project_id == project.id) {
        skipped_existing.push(project.slug.clone());
    } else {
        let locked = LockedMod {
            name: project.name,
            slug: project.slug,
            platform: Platform::CurseForge,
            project_id: project.id,
            version_id: chosen.id.clone(),
            version_number: chosen.version_number.clone(),
            side,
            enabled: true,
            filename: file.filename.clone(),
            url: file.url.clone(),
            size: file.size,
            sha1: file.sha1.clone(),
            sha256: None,
            sha512: None,
            required_by: Vec::new(),
        };
        added.push(locked.clone());
        lock.locked_mods.push(locked);
    }

    manifest.save(workspace_dir)?;
    lock.save(workspace_dir)?;
    record_license_metadata(
        workspace_dir,
        "curseforge",
        &[(cf_slug, cf_id, cf_license, cf_allow_dist)],
    );
    sync_mods_dir(workspace_dir, &lock).await?;

    Ok(AddModOutcome {
        added,
        skipped_existing,
    })
}

fn record_license_metadata(
    workspace_dir: &Path,
    platform: &str,
    entries: &[(String, String, Option<String>, Option<bool>)],
) {
    if entries.is_empty() {
        return;
    }
    let mut studio = StudioMetadata::load_or_default(workspace_dir);
    let cache = CacheIndex::open_default();
    let mut touched = false;
    for (slug, proj_id, lic, allow_dist) in entries {
        if let Some(meta) = studio.mods.get_mut(slug) {
            if lic.is_some() {
                meta.license_id = lic.clone();
                touched = true;
            }
            if allow_dist.is_some() {
                meta.allow_mod_distribution = *allow_dist;
                touched = true;
            }
        }
        if let Some(idx) = &cache {
            let _ = idx.record_license_meta(proj_id, platform, lic.as_deref(), *allow_dist);
        }
    }
    if touched {
        let _ = studio.save(workspace_dir);
    }
}

fn global_jar_cache_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("modpack-studio").join("jars"))
}

fn link_or_copy(src: &Path, dst: &Path) -> std::io::Result<()> {
    if dst.exists() {
        let _ = std::fs::remove_file(dst);
    }
    if std::fs::hard_link(src, dst).is_ok() {
        return Ok(());
    }
    std::fs::copy(src, dst)?;
    Ok(())
}

/// Download a Modrinth shader, resourcepack, or datapack directly into its target workspace folder.
pub async fn install_modrinth_asset(
    workspace_dir: &Path,
    id_or_slug: &str,
    project_type: &str,
    mc_version: Option<&str>,
) -> Result<String> {
    let target_folder = match project_type {
        "shader" => "shaderpacks",
        "resourcepack" => "resourcepacks",
        "datapack" => "datapacks",
        other => {
            return Err(CoreError::Other(format!(
                "Unsupported asset type: {other}"
            )))
        }
    };

    let client = ModrinthClient::new();
    let versions = client.get_versions(id_or_slug, mc_version, None).await?;
    let chosen = versions
        .first()
        .ok_or_else(|| CoreError::Other(format!("No compatible version found for `{id_or_slug}`")))?;
    let file = chosen
        .files
        .iter()
        .find(|f| f.primary)
        .or_else(|| chosen.files.first())
        .ok_or_else(|| CoreError::Other("No downloadable file found".to_string()))?;

    let dest_dir = workspace_dir.join(target_folder);
    tokio::fs::create_dir_all(&dest_dir).await?;
    let dest = dest_dir.join(&file.filename);

    let http = Client::builder()
        .user_agent(concat!("modpack-studio/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let bytes = http
        .get(&file.url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    tokio::fs::write(&dest, &bytes).await?;

    if matches!(target_folder, "resourcepacks" | "shaderpacks") {
        let sha256 = sha256_hex(&bytes);
        let _ = write_packwiz_asset_metafile(
            workspace_dir,
            target_folder,
            id_or_slug,
            &chosen.name,
            &file.filename,
            &file.url,
            &sha256,
            &chosen.project_id,
            &chosen.id,
        );
    }

    Ok(format!("{target_folder}/{}", file.filename))
}

async fn sha1_file(path: &Path) -> Result<String> {
    let bytes = tokio::fs::read(path).await?;
    Ok(hex_sha1(&bytes))
}

async fn sha256_file(path: &Path) -> Result<String> {
    let bytes = tokio::fs::read(path).await?;
    Ok(sha256_hex(&bytes))
}

fn hex_sha1(bytes: &[u8]) -> String {
    let digest = Sha1::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}
