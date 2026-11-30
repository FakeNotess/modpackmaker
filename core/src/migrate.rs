use crate::error::Result;
use crate::manifest::PackManifest;
use crate::model::{ModLoader, Platform};
use crate::modrinth::ModrinthClient;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationModStatus {
    pub name: String,
    pub slug: String,
    pub compatible: bool,
    pub target_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationReport {
    pub from_mc: String,
    pub from_loader: ModLoader,
    pub target_mc: String,
    pub target_loader: ModLoader,
    pub compatible_count: usize,
    pub missing_count: usize,
    pub mods: Vec<MigrationModStatus>,
}

/// Check every Modrinth mod in `pack.toml` for compatibility with a target Minecraft version & loader.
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
                compatible: false,
                target_version: None,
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
                compatible: true,
                target_version: Some(latest.version_number.clone()),
            });
        } else {
            missing_count += 1;
            mods.push(MigrationModStatus {
                name: entry.name.clone(),
                slug: entry.slug.clone(),
                compatible: false,
                target_version: None,
            });
        }
    }

    Ok(MigrationReport {
        from_mc: manifest.mc_version,
        from_loader: manifest.loader,
        target_mc: target_mc.to_string(),
        target_loader,
        compatible_count,
        missing_count,
        mods,
    })
}
