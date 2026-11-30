use crate::error::{CoreError, Result};
use crate::manifest::{init_pack, PackManifest};
use crate::model::{ModLoader, Platform, Side};
use crate::modrinth::ModrinthClient;
use crate::sync::add_modrinth_mod;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationModStatus {
    pub name: String,
    pub slug: String,
    pub platform: Platform,
    pub side: Side,
    pub current_version: Option<String>,
    pub compatible: bool,
    pub target_version: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationReport {
    pub from_mc: String,
    pub from_loader: ModLoader,
    pub target_mc: String,
    pub target_loader: ModLoader,
    pub compatible_count: usize,
    pub missing_count: usize,
    pub override_folders: Vec<String>,
    pub mods: Vec<MigrationModStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationOptions {
    pub copy_configs: bool,
    pub copy_kubejs: bool,
    pub copy_datapacks: bool,
    pub copy_resource_and_shaders: bool,
    pub copy_options_txt: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationExecutionResult {
    pub target_path: String,
    pub pack_name: String,
    pub target_mc: String,
    pub target_loader: ModLoader,
    pub migrated_mods: usize,
    pub skipped_mods: Vec<String>,
    pub copied_files: usize,
    pub report_path: String,
}

/// Check every mod in `pack.toml` for compatibility with a target Minecraft version & loader,
/// and detect transferable override folders (`config/`, `kubejs/`, `datapacks/`, etc.).
pub async fn check_migration(
    workspace_dir: &Path,
    target_mc: &str,
    target_loader: ModLoader,
) -> Result<MigrationReport> {
    let manifest = PackManifest::load(workspace_dir)?;
    let client = ModrinthClient::new();

    let mut mods = Vec::new();
    let mut compatible_count = 0usize;
    let mut missing_count = 0usize;

    for entry in &manifest.mods {
        if entry.platform != Platform::Modrinth {
            missing_count += 1;
            mods.push(MigrationModStatus {
                name: entry.name.clone(),
                slug: entry.slug.clone(),
                platform: entry.platform,
                side: entry.side,
                current_version: entry.version_pin.clone(),
                compatible: false,
                target_version: None,
                reason: "Non-Modrinth mod (CurseForge/manual — verify manually)".to_string(),
            });
            continue;
        }

        let versions = client
            .get_versions(&entry.project_id, Some(target_mc), Some(target_loader))
            .await
            .unwrap_or_default();

        if let Some(latest) = versions.first() {
            compatible_count += 1;
            mods.push(MigrationModStatus {
                name: entry.name.clone(),
                slug: entry.slug.clone(),
                platform: entry.platform,
                side: entry.side,
                current_version: entry.version_pin.clone(),
                compatible: true,
                target_version: Some(latest.version_number.clone()),
                reason: format!("Found compatible release {}", latest.version_number),
            });
        } else {
            missing_count += 1;
            mods.push(MigrationModStatus {
                name: entry.name.clone(),
                slug: entry.slug.clone(),
                platform: entry.platform,
                side: entry.side,
                current_version: entry.version_pin.clone(),
                compatible: false,
                target_version: None,
                reason: format!("No release for MC {target_mc} ({target_loader})"),
            });
        }
    }

    let mut override_folders = Vec::new();
    for candidate in [
        "config",
        "defaultconfigs",
        "kubejs",
        "datapacks",
        "resourcepacks",
        "shaderpacks",
        "options.txt",
        "servers.dat",
    ] {
        if workspace_dir.join(candidate).exists() {
            override_folders.push(candidate.to_string());
        }
    }

    Ok(MigrationReport {
        from_mc: manifest.mc_version,
        from_loader: manifest.loader,
        target_mc: target_mc.to_string(),
        target_loader,
        compatible_count,
        missing_count,
        override_folders,
        mods,
    })
}

/// Automatically create a new modpack instance in `target_dir` for `target_mc` + `target_loader`,
/// install every compatible Modrinth mod, transfer selected configs/scripts/overrides, and
/// write `MIGRATION_REPORT.md`.
pub async fn execute_migration(
    source_dir: &Path,
    target_dir: &Path,
    new_pack_name: Option<String>,
    target_mc: &str,
    target_loader: ModLoader,
    options: MigrationOptions,
) -> Result<MigrationExecutionResult> {
    if source_dir == target_dir {
        return Err(CoreError::Other(
            "Destination folder must be different from the current workspace.".to_string(),
        ));
    }

    let source_manifest = PackManifest::load(source_dir)?;
    let pack_name = new_pack_name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{} ({})", source_manifest.name, target_mc));

    fs::create_dir_all(target_dir)?;
    let mut new_manifest = init_pack(target_dir, pack_name.clone(), target_mc.to_string(), target_loader)?;
    new_manifest.description = source_manifest.description.clone();
    new_manifest.author = source_manifest.author.clone();
    new_manifest.save(target_dir)?;

    let mut migrated_mods = 0usize;
    let mut migrated_lines = Vec::new();
    let mut skipped_mods = Vec::new();

    for entry in &source_manifest.mods {
        if !entry.enabled {
            skipped_mods.push(format!("{} (disabled in source pack)", entry.name));
            continue;
        }
        if entry.platform != Platform::Modrinth {
            skipped_mods.push(format!("{} (non-Modrinth — install manually)", entry.name));
            continue;
        }

        match add_modrinth_mod(target_dir, &entry.project_id, entry.side, None).await {
            Ok(outcome) => {
                migrated_mods += 1;
                let ver_label = outcome
                    .added
                    .first()
                    .map(|m| m.version_number.as_str())
                    .unwrap_or("installed");
                migrated_lines.push(format!(
                    "- **{}** (`{}`) -> `{}`",
                    entry.name, entry.slug, ver_label
                ));
            }
            Err(err) => {
                skipped_mods.push(format!("{} ({err})", entry.name));
            }
        }
    }

    let mut copied_files = 0usize;
    let mut copied_sections = Vec::new();

    if options.copy_configs {
        for sub in ["config", "defaultconfigs"] {
            let n = copy_if_exists(&source_dir.join(sub), &target_dir.join(sub))?;
            if n > 0 {
                copied_files += n;
                copied_sections.push(format!("`{sub}/` ({n} files)"));
            }
        }
    }
    if options.copy_kubejs {
        let n = copy_if_exists(&source_dir.join("kubejs"), &target_dir.join("kubejs"))?;
        if n > 0 {
            copied_files += n;
            copied_sections.push(format!("`kubejs/` ({n} files)"));
        }
    }
    if options.copy_datapacks {
        let n = copy_if_exists(&source_dir.join("datapacks"), &target_dir.join("datapacks"))?;
        if n > 0 {
            copied_files += n;
            copied_sections.push(format!("`datapacks/` ({n} files)"));
        }
    }
    if options.copy_resource_and_shaders {
        for sub in ["resourcepacks", "shaderpacks"] {
            let n = copy_if_exists(&source_dir.join(sub), &target_dir.join(sub))?;
            if n > 0 {
                copied_files += n;
                copied_sections.push(format!("`{sub}/` ({n} files)"));
            }
        }
    }
    if options.copy_options_txt {
        for f in ["options.txt", "servers.dat"] {
            let n = copy_if_exists(&source_dir.join(f), &target_dir.join(f))?;
            if n > 0 {
                copied_files += n;
                copied_sections.push(format!("`{f}`"));
            }
        }
    }

    let report_md = format!(
        "# Migration Report — {pack_name}\n\n\
         - **Source:** `{from_mc}` ({from_loader}) at `{src}`\n\
         - **Target:** `{target_mc}` ({target_loader}) at `{dst}`\n\
         - **Migrated Mods:** {migrated_mods}\n\
         - **Skipped / Manual Attention:** {skipped_len}\n\
         - **Transferred Override Files:** {copied_files} ({sections})\n\n\
         ## Migrated Mods\n{migrated_list}\n\n\
         ## Skipped / Needs Manual Review\n{skipped_list}\n",
        from_mc = source_manifest.mc_version,
        from_loader = source_manifest.loader,
        src = source_dir.display(),
        dst = target_dir.display(),
        skipped_len = skipped_mods.len(),
        sections = if copied_sections.is_empty() {
            "none".to_string()
        } else {
            copied_sections.join(", ")
        },
        migrated_list = if migrated_lines.is_empty() {
            "_None_".to_string()
        } else {
            migrated_lines.join("\n")
        },
        skipped_list = if skipped_mods.is_empty() {
            "_None — all mods migrated cleanly!_".to_string()
        } else {
            skipped_mods
                .iter()
                .map(|s| format!("- {s}"))
                .collect::<Vec<_>>()
                .join("\n")
        },
    );

    let report_path = target_dir.join("MIGRATION_REPORT.md");
    fs::write(&report_path, report_md)?;

    Ok(MigrationExecutionResult {
        target_path: target_dir.display().to_string(),
        pack_name,
        target_mc: target_mc.to_string(),
        target_loader,
        migrated_mods,
        skipped_mods,
        copied_files,
        report_path: report_path.display().to_string(),
    })
}

fn copy_if_exists(src: &Path, dst: &Path) -> Result<usize> {
    if !src.exists() {
        return Ok(0);
    }
    if src.is_file() {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dst)?;
        return Ok(1);
    }
    let mut count = 0usize;
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        let target = dst.join(entry.file_name());
        count += copy_if_exists(&p, &target)?;
    }
    Ok(count)
}
