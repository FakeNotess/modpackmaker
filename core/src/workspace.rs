use crate::error::{CoreError, Result};
use crate::manifest::PackManifest;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// External launcher source detected on the user's machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LauncherKind {
    PrismLauncher,
    MultiMc,
    ModrinthApp,
    CurseForgeApp,
    AtLauncher,
    FtbApp,
    GdLauncher,
    OfficialMinecraft,
    CustomFolder,
}

impl LauncherKind {
    pub fn display_name(&self) -> &'static str {
        match self {
            LauncherKind::PrismLauncher => "Prism Launcher",
            LauncherKind::MultiMc => "MultiMC",
            LauncherKind::ModrinthApp => "Modrinth App",
            LauncherKind::CurseForgeApp => "CurseForge",
            LauncherKind::AtLauncher => "ATLauncher",
            LauncherKind::FtbApp => "FTB App",
            LauncherKind::GdLauncher => "GDLauncher",
            LauncherKind::OfficialMinecraft => "Minecraft (.minecraft)",
            LauncherKind::CustomFolder => "Custom Folder",
        }
    }
}

/// Known launcher modpack root folder on disk for quick navigation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LauncherLocation {
    pub launcher: LauncherKind,
    pub label: String,
    pub root_path: String,
    pub exists: bool,
    pub instance_count: usize,
}

/// Summary of a detected launcher instance or modpack folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedInstance {
    pub name: String,
    pub path: String,
    pub launcher: LauncherKind,
    pub launcher_label: String,
    pub has_pack_toml: bool,
    pub mod_count: usize,
    pub mc_version: Option<String>,
    pub loader: Option<String>,
}

/// Combined scan result containing quick-jump launcher roots and discovered instances.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LauncherScanResult {
    pub locations: Vec<LauncherLocation>,
    pub instances: Vec<DetectedInstance>,
}

/// Entry in the IDE file explorer tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceNode {
    pub name: String,
    pub relative_path: String,
    pub is_dir: bool,
    pub children: Vec<WorkspaceNode>,
}

/// Scan standard Windows/macOS/Linux locations for launcher directories and modpack instances.
pub fn scan_launchers() -> LauncherScanResult {
    let data_dir = dirs::data_dir();
    let local_dir = dirs::data_local_dir();
    let home_dir = dirs::home_dir();

    let mut candidate_roots: Vec<(LauncherKind, PathBuf, bool)> = Vec::new();
    // tuple: (kind, path, is_single_instance_dir)
    if let Some(roaming) = &data_dir {
        candidate_roots.push((
            LauncherKind::PrismLauncher,
            roaming.join("PrismLauncher").join("instances"),
            false,
        ));
        candidate_roots.push((
            LauncherKind::MultiMc,
            roaming.join("MultiMC").join("instances"),
            false,
        ));
        candidate_roots.push((
            LauncherKind::ModrinthApp,
            roaming.join("ModrinthApp").join("profiles"),
            false,
        ));
        candidate_roots.push((
            LauncherKind::ModrinthApp,
            roaming.join("com.modrinth.theseus").join("profiles"),
            false,
        ));
        candidate_roots.push((
            LauncherKind::AtLauncher,
            roaming.join("ATLauncher").join("instances"),
            false,
        ));
        candidate_roots.push((
            LauncherKind::GdLauncher,
            roaming.join("gdlauncher_next").join("instances"),
            false,
        ));
        candidate_roots.push((
            LauncherKind::GdLauncher,
            roaming.join("gdlauncher_carbon").join("instances"),
            false,
        ));
        candidate_roots.push((
            LauncherKind::OfficialMinecraft,
            roaming.join(".minecraft"),
            true,
        ));
    }
    if let Some(local) = &local_dir {
        candidate_roots.push((
            LauncherKind::FtbApp,
            local.join("FTB").join("instances"),
            false,
        ));
    }
    if let Some(home) = &home_dir {
        candidate_roots.push((
            LauncherKind::CurseForgeApp,
            home.join("curseforge").join("minecraft").join("Instances"),
            false,
        ));
        candidate_roots.push((
            LauncherKind::CurseForgeApp,
            home.join("Documents")
                .join("curseforge")
                .join("minecraft")
                .join("Instances"),
            false,
        ));
        candidate_roots.push((
            LauncherKind::FtbApp,
            home.join(".ftba").join("instances"),
            false,
        ));
    }

    let mut locations = Vec::new();
    let mut instances = Vec::new();
    let mut seen_roots = std::collections::HashSet::new();
    let mut seen_instance_paths = std::collections::HashSet::new();

    for (launcher, root, is_single) in candidate_roots {
        if !root.is_dir() {
            continue;
        }
        let canonical = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
        if !seen_roots.insert(canonical) {
            continue;
        }

        let mut found_here = 0usize;

        if is_single {
            let mods_dir = root.join("mods");
            if mods_dir.is_dir() || root.join("pack.toml").exists() {
                let key = root.display().to_string();
                if seen_instance_paths.insert(key.clone()) {
                    let (mc_version, loader) = infer_instance_metadata(&root, &root);
                    instances.push(DetectedInstance {
                        name: "Default .minecraft".to_string(),
                        path: key,
                        launcher,
                        launcher_label: launcher.display_name().to_string(),
                        has_pack_toml: root.join("pack.toml").exists(),
                        mod_count: count_jars(&mods_dir),
                        mc_version,
                        loader,
                    });
                    found_here += 1;
                }
            }
        } else if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let inst_dir = entry.path();
                if !inst_dir.is_dir() {
                    continue;
                }
                let game_dir = resolve_game_dir(&inst_dir);
                let mods_dir = game_dir.join("mods");
                if !mods_dir.is_dir() && !game_dir.join("pack.toml").exists() {
                    continue;
                }
                let key = game_dir.display().to_string();
                if !seen_instance_paths.insert(key.clone()) {
                    continue;
                }
                let (mc_version, loader) = infer_instance_metadata(&inst_dir, &game_dir);
                let name = entry.file_name().to_string_lossy().to_string();
                instances.push(DetectedInstance {
                    name,
                    path: key,
                    launcher,
                    launcher_label: launcher.display_name().to_string(),
                    has_pack_toml: game_dir.join("pack.toml").exists(),
                    mod_count: count_jars(&mods_dir),
                    mc_version,
                    loader,
                });
                found_here += 1;
            }
        }

        locations.push(LauncherLocation {
            launcher,
            label: launcher.display_name().to_string(),
            root_path: root.display().to_string(),
            exists: true,
            instance_count: found_here,
        });
    }

    instances.sort_by(|a, b| {
        b.has_pack_toml
            .cmp(&a.has_pack_toml)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    LauncherScanResult {
        locations,
        instances,
    }
}

/// Backward-compatible wrapper returning detected launcher instances.
pub fn detect_launcher_instances() -> Vec<DetectedInstance> {
    scan_launchers().instances
}

fn infer_instance_metadata(
    instance_dir: &Path,
    game_dir: &Path,
) -> (Option<String>, Option<String>) {
    // 1. Prefer pack.toml if already adopted
    if let Ok(manifest) = PackManifest::load(game_dir) {
        return (
            Some(manifest.mc_version),
            Some(manifest.loader.to_string()),
        );
    }

    // 2. Prism / MultiMC: mmc-pack.json in instance_dir
    let mmc_pack = instance_dir.join("mmc-pack.json");
    if mmc_pack.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&mmc_pack) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(comps) = val.get("components").and_then(|c| c.as_array()) {
                    let mut mc = None;
                    let mut loader = None;
                    for comp in comps {
                        let uid = comp.get("uid").and_then(|u| u.as_str()).unwrap_or("");
                        let ver = comp.get("version").and_then(|v| v.as_str());
                        match uid {
                            "net.minecraft" => mc = ver.map(ToString::to_string),
                            "net.fabricmc.fabric-loader" => loader = Some("fabric".to_string()),
                            "net.neoforged" => loader = Some("neoforge".to_string()),
                            "net.minecraftforge" => loader = Some("forge".to_string()),
                            "org.quiltmc.quilt-loader" => loader = Some("quilt".to_string()),
                            _ => {}
                        }
                    }
                    if mc.is_some() || loader.is_some() {
                        return (mc, loader);
                    }
                }
            }
        }
    }

    // 3. Modrinth App: profile.json in game_dir
    let mr_profile = game_dir.join("profile.json");
    if mr_profile.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&mr_profile) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                let meta = val.get("metadata").unwrap_or(&val);
                let mc = meta
                    .get("game_version")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                let loader = meta
                    .get("loader")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_ascii_lowercase());
                if mc.is_some() || loader.is_some() {
                    return (mc, loader);
                }
            }
        }
    }

    // 4. CurseForge App: minecraftinstance.json in game_dir
    let cf_inst = game_dir.join("minecraftinstance.json");
    if cf_inst.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&cf_inst) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                let bml = val.get("baseModLoader");
                let mc = bml
                    .and_then(|b| b.get("minecraftVersion"))
                    .and_then(|v| v.as_str())
                    .or_else(|| val.get("gameVersion").and_then(|v| v.as_str()))
                    .map(ToString::to_string);
                let loader_raw = bml
                    .and_then(|b| b.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let loader = if loader_raw.contains("neoforge") {
                    Some("neoforge".to_string())
                } else if loader_raw.contains("fabric") {
                    Some("fabric".to_string())
                } else if loader_raw.contains("quilt") {
                    Some("quilt".to_string())
                } else if loader_raw.contains("forge") {
                    Some("forge".to_string())
                } else {
                    None
                };
                if mc.is_some() || loader.is_some() {
                    return (mc, loader);
                }
            }
        }
    }

    (None, None)
}

fn resolve_game_dir(instance_dir: &Path) -> PathBuf {
    for candidate in [".minecraft", "minecraft"] {
        let sub = instance_dir.join(candidate);
        if sub.is_dir() {
            return sub;
        }
    }
    instance_dir.to_path_buf()
}

fn count_jars(mods_dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(mods_dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.ends_with(".jar") || name.ends_with(".jar.disabled")
        })
        .count()
}

/// Build a shallow-to-moderate file tree for the IDE workspace explorer (skipping `saves/`, `logs/`, `.git/`).
pub fn list_workspace_tree(workspace_dir: &Path, max_depth: usize) -> Result<Vec<WorkspaceNode>> {
    if !workspace_dir.is_dir() {
        return Err(CoreError::Other(format!(
            "Workspace directory does not exist: {}",
            workspace_dir.display()
        )));
    }
    collect_nodes(workspace_dir, workspace_dir, 0, max_depth)
}

fn collect_nodes(
    root: &Path,
    dir: &Path,
    depth: usize,
    max_depth: usize,
) -> Result<Vec<WorkspaceNode>> {
    if depth > max_depth {
        return Ok(Vec::new());
    }
    let mut nodes = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if matches!(
            name.as_str(),
            ".git"
                | ".modpack-studio"
                | ".studio"
                | "saves"
                | "screenshots"
                | "crash-reports"
                | "logs"
                | "node_modules"
                | "target"
        ) {
            continue;
        }
        let path = entry.path();
        let is_dir = path.is_dir();
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let children = if is_dir && depth < max_depth {
            collect_nodes(root, &path, depth + 1, max_depth)?
        } else {
            Vec::new()
        };
        nodes.push(WorkspaceNode {
            name,
            relative_path: rel,
            is_dir,
            children,
        });
    }
    nodes.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    Ok(nodes)
}

/// Safely read a UTF-8 text/config/script file inside `workspace_dir` (prevents path traversal).
pub fn read_workspace_file(workspace_dir: &Path, relative_path: &str) -> Result<String> {
    let target = safe_join(workspace_dir, relative_path)?;
    Ok(std::fs::read_to_string(target)?)
}

/// Safely write a UTF-8 text/config/script file inside `workspace_dir` (prevents path traversal).
pub fn write_workspace_file(
    workspace_dir: &Path,
    relative_path: &str,
    content: &str,
) -> Result<()> {
    let target = safe_join(workspace_dir, relative_path)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(target, content)?;
    Ok(())
}

/// Safely create a directory inside `workspace_dir` (prevents path traversal).
pub fn create_workspace_dir(workspace_dir: &Path, relative_path: &str) -> Result<()> {
    let target = safe_join(workspace_dir, relative_path)?;
    std::fs::create_dir_all(target)?;
    Ok(())
}

/// Safely delete a file or empty/nested directory inside `workspace_dir` (prevents path traversal).
pub fn delete_workspace_path(workspace_dir: &Path, relative_path: &str) -> Result<()> {
    if relative_path.trim().is_empty() {
        return Err(CoreError::Other("Cannot delete workspace root.".to_string()));
    }
    let target = safe_join(workspace_dir, relative_path)?;
    if !target.exists() {
        return Ok(());
    }
    if target.is_dir() {
        std::fs::remove_dir_all(target)?;
    } else {
        std::fs::remove_file(target)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceAssetInfo {
    pub filename: String,
    pub enabled: bool,
    pub size_bytes: u64,
}

/// List resourcepacks or shaderpacks with enabled/disabled status.
pub fn list_instance_assets(workspace_dir: &Path, folder: &str) -> Result<Vec<InstanceAssetInfo>> {
    if !matches!(folder, "resourcepacks" | "shaderpacks") {
        return Err(CoreError::Other(format!(
            "Unsupported asset folder: {folder}"
        )));
    }
    let dir = workspace_dir.join(folder);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let raw_name = entry.file_name().to_string_lossy().to_string();
        if raw_name.ends_with(".pw.toml") || raw_name.ends_with(".txt") {
            continue;
        }
        let (enabled, filename) = if let Some(base) = raw_name.strip_suffix(".disabled") {
            (false, base.to_string())
        } else {
            (true, raw_name)
        };
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        items.push(InstanceAssetInfo {
            filename,
            enabled,
            size_bytes,
        });
    }
    items.sort_by_key(|a| a.filename.to_lowercase());
    Ok(items)
}

/// Toggle a resourcepack or shaderpack between enabled and `.disabled`.
pub fn toggle_instance_asset(
    workspace_dir: &Path,
    folder: &str,
    filename: &str,
    enabled: bool,
) -> Result<bool> {
    if !matches!(folder, "resourcepacks" | "shaderpacks") {
        return Err(CoreError::Other(format!(
            "Unsupported asset folder: {folder}"
        )));
    }
    if filename.contains("..") || filename.contains('/') || filename.contains('\\') {
        return Err(CoreError::Other("Invalid asset filename.".to_string()));
    }
    let dir = workspace_dir.join(folder);
    let active = dir.join(filename);
    let disabled = dir.join(format!("{filename}.disabled"));
    if enabled && disabled.is_file() && !active.exists() {
        std::fs::rename(disabled, active)?;
        return Ok(true);
    }
    if !enabled && active.is_file() && !disabled.exists() {
        std::fs::rename(active, disabled)?;
        return Ok(true);
    }
    Ok(false)
}

fn safe_join(workspace_dir: &Path, relative_path: &str) -> Result<PathBuf> {
    let rel = Path::new(relative_path);
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(CoreError::Other(format!(
            "Invalid workspace relative path: {relative_path}"
        )));
    }
    Ok(workspace_dir.join(rel))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn workspace_read_write_blocks_traversal() {
        let dir = tempdir().unwrap();
        write_workspace_file(dir.path(), "config/test.toml", "enabled = true\n").unwrap();
        let text = read_workspace_file(dir.path(), "config/test.toml").unwrap();
        assert_eq!(text, "enabled = true\n");

        let err = read_workspace_file(dir.path(), "../outside.txt");
        assert!(err.is_err());
    }

    #[test]
    fn infers_prism_mmc_pack_metadata() {
        let dir = tempdir().unwrap();
        let inst = dir.path().join("MyPrismPack");
        let mc_dir = inst.join(".minecraft");
        std::fs::create_dir_all(&mc_dir).unwrap();
        std::fs::write(
            inst.join("mmc-pack.json"),
            r#"{"components":[{"uid":"net.minecraft","version":"1.20.1"},{"uid":"net.neoforged","version":"47.1.0"}]}"#,
        )
        .unwrap();

        let (mc, loader) = infer_instance_metadata(&inst, &mc_dir);
        assert_eq!(mc.as_deref(), Some("1.20.1"));
        assert_eq!(loader.as_deref(), Some("neoforge"));
    }

    #[test]
    fn lists_and_toggles_resourcepacks_and_shaderpacks() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("resourcepacks")).unwrap();
        std::fs::write(dir.path().join("resourcepacks/Faithful.zip"), b"zip").unwrap();

        assert!(toggle_instance_asset(dir.path(), "resourcepacks", "Faithful.zip", false).unwrap());
        let assets = list_instance_assets(dir.path(), "resourcepacks").unwrap();
        assert_eq!(assets.len(), 1);
        assert!(!assets[0].enabled);

        assert!(toggle_instance_asset(dir.path(), "resourcepacks", "Faithful.zip", true).unwrap());
        let assets = list_instance_assets(dir.path(), "resourcepacks").unwrap();
        assert!(assets[0].enabled);
    }
}
