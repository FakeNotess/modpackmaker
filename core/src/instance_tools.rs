use crate::error::{CoreError, Result};
use crate::export::ExportOutcome;
use crate::manifest::PackManifest;
use crate::model::ModLoader;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const INSTANCE_SETTINGS_FILE: &str = ".studio/instance_settings.json";

/// MultiMC / Prism-compatible per-instance JVM, memory, window, and hook settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceLaunchSettings {
    pub min_memory_mb: u32,
    pub max_memory_mb: u32,
    pub jvm_args: String,
    pub pre_launch_command: String,
    pub post_exit_command: String,
    pub window_width: u32,
    pub window_height: u32,
    pub start_maximized: bool,
    pub notes: String,
}

impl Default for InstanceLaunchSettings {
    fn default() -> Self {
        Self {
            min_memory_mb: 1024,
            max_memory_mb: 4096,
            jvm_args: String::new(),
            pre_launch_command: String::new(),
            post_exit_command: String::new(),
            window_width: 854,
            window_height: 480,
            start_maximized: false,
            notes: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloneInstanceOptions {
    pub copy_mods: bool,
    pub copy_configs: bool,
    pub copy_kubejs: bool,
    pub copy_resourcepacks: bool,
    pub copy_shaderpacks: bool,
    pub copy_saves: bool,
    pub copy_screenshots: bool,
}

impl Default for CloneInstanceOptions {
    fn default() -> Self {
        Self {
            copy_mods: true,
            copy_configs: true,
            copy_kubejs: true,
            copy_resourcepacks: true,
            copy_shaderpacks: true,
            copy_saves: false,
            copy_screenshots: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloneInstanceOutcome {
    pub target_path: String,
    pub copied_files: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldSaveInfo {
    pub folder_name: String,
    pub size_bytes: u64,
    pub modified_epoch: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceAssetInfo {
    pub filename: String,
    pub enabled: bool,
    pub size_bytes: u64,
}

/// Locate a sibling/parent MultiMC or Prism `instance.cfg` if `workspace_dir` is `.minecraft/`.
fn find_mmc_instance_cfg(workspace_dir: &Path) -> Option<PathBuf> {
    let direct = workspace_dir.join("instance.cfg");
    if direct.is_file() {
        return Some(direct);
    }
    if let Some(parent) = workspace_dir.parent() {
        let parent_cfg = parent.join("instance.cfg");
        if parent_cfg.is_file() {
            return Some(parent_cfg);
        }
    }
    None
}

/// Load per-instance launch settings from `.studio/instance_settings.json` (or MultiMC `instance.cfg`).
pub fn load_instance_settings(workspace_dir: &Path) -> InstanceLaunchSettings {
    let studio_path = workspace_dir.join(INSTANCE_SETTINGS_FILE);
    if let Ok(raw) = fs::read_to_string(&studio_path) {
        if let Ok(cfg) = serde_json::from_str::<InstanceLaunchSettings>(&raw) {
            return cfg;
        }
    }

    // Fallback: import existing MultiMC / Prism `instance.cfg` values if present
    let mut settings = InstanceLaunchSettings::default();
    if let Some(cfg_path) = find_mmc_instance_cfg(workspace_dir) {
        if let Ok(raw) = fs::read_to_string(cfg_path) {
            for line in raw.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    let val = v.trim();
                    match k.trim() {
                        "MinMemAlloc" => {
                            if let Ok(n) = val.parse::<u32>() {
                                settings.min_memory_mb = n;
                            }
                        }
                        "MaxMemAlloc" => {
                            if let Ok(n) = val.parse::<u32>() {
                                settings.max_memory_mb = n;
                            }
                        }
                        "JvmArgs" => settings.jvm_args = val.to_string(),
                        "PreLaunchCommand" => settings.pre_launch_command = val.to_string(),
                        "PostExitCommand" => settings.post_exit_command = val.to_string(),
                        "MinecraftWinWidth" => {
                            if let Ok(n) = val.parse::<u32>() {
                                settings.window_width = n;
                            }
                        }
                        "MinecraftWinHeight" => {
                            if let Ok(n) = val.parse::<u32>() {
                                settings.window_height = n;
                            }
                        }
                        "LaunchMaximized" => {
                            settings.start_maximized = val.eq_ignore_ascii_case("true");
                        }
                        "notes" => settings.notes = val.replace("\\n", "\n"),
                        _ => {}
                    }
                }
            }
        }
    }
    settings
}

/// Save per-instance launch settings to `.studio/instance_settings.json` and sync to `instance.cfg` if present.
pub fn save_instance_settings(
    workspace_dir: &Path,
    settings: &InstanceLaunchSettings,
) -> Result<()> {
    let studio_path = workspace_dir.join(INSTANCE_SETTINGS_FILE);
    if let Some(parent) = studio_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(studio_path, serde_json::to_string_pretty(settings)?)?;

    // Sync directly to MultiMC / Prism `instance.cfg` if this workspace belongs to one
    if let Some(cfg_path) = find_mmc_instance_cfg(workspace_dir) {
        let existing = fs::read_to_string(&cfg_path).unwrap_or_default();
        let updates: [(&str, String); 11] = [
            ("OverrideMemory", "true".to_string()),
            ("MinMemAlloc", settings.min_memory_mb.to_string()),
            ("MaxMemAlloc", settings.max_memory_mb.to_string()),
            (
                "OverrideJavaArgs",
                (!settings.jvm_args.trim().is_empty()).to_string(),
            ),
            ("JvmArgs", settings.jvm_args.clone()),
            (
                "OverrideCommands",
                (!settings.pre_launch_command.trim().is_empty()
                    || !settings.post_exit_command.trim().is_empty())
                .to_string(),
            ),
            ("PreLaunchCommand", settings.pre_launch_command.clone()),
            ("PostExitCommand", settings.post_exit_command.clone()),
            ("MinecraftWinWidth", settings.window_width.to_string()),
            ("MinecraftWinHeight", settings.window_height.to_string()),
            ("LaunchMaximized", settings.start_maximized.to_string()),
        ];

        let mut seen = std::collections::HashSet::new();
        let mut lines: Vec<String> = Vec::new();
        for line in existing.lines() {
            if let Some((k, _)) = line.split_once('=') {
                let key = k.trim();
                if let Some((_, new_val)) = updates.iter().find(|(uk, _)| *uk == key) {
                    lines.push(format!("{key}={new_val}"));
                    seen.insert(key.to_string());
                    continue;
                }
            }
            lines.push(line.to_string());
        }
        for (k, v) in &updates {
            if !seen.contains(*k) {
                lines.push(format!("{k}={v}"));
            }
        }
        fs::write(cfg_path, lines.join("\n") + "\n")?;
    }

    Ok(())
}

/// MultiMC-style Instance Cloning: copy a workspace to `target_dir` with selectable folders
/// and update `pack.toml`'s name to `new_name`.
pub fn clone_instance(
    source_dir: &Path,
    target_dir: &Path,
    new_name: &str,
    options: &CloneInstanceOptions,
) -> Result<CloneInstanceOutcome> {
    if target_dir == source_dir {
        return Err(CoreError::Other(
            "Target clone directory must be different from source workspace.".to_string(),
        ));
    }
    fs::create_dir_all(target_dir)?;

    let mut copied_files = 0usize;
    for file in ["pack.toml", "index.toml", "options.txt"] {
        let src = source_dir.join(file);
        if src.is_file() {
            fs::copy(&src, target_dir.join(file))?;
            copied_files += 1;
        }
    }

    // Copy `.studio/metadata.json` and `.studio/instance_settings.json` (not heavy snapshots/runners)
    for rel in [".studio/metadata.json", INSTANCE_SETTINGS_FILE] {
        let src = source_dir.join(rel);
        if src.is_file() {
            let dst = target_dir.join(rel);
            if let Some(p) = dst.parent() {
                fs::create_dir_all(p)?;
            }
            fs::copy(&src, &dst)?;
            copied_files += 1;
        }
    }

    let folders: [(&str, bool); 9] = [
        ("mods", options.copy_mods),
        ("config", options.copy_configs),
        ("defaultconfigs", options.copy_configs),
        ("serverconfig", options.copy_configs),
        ("kubejs", options.copy_kubejs),
        ("datapacks", options.copy_configs),
        ("resourcepacks", options.copy_resourcepacks),
        ("shaderpacks", options.copy_shaderpacks),
        ("saves", options.copy_saves),
    ];
    for (folder, include) in folders {
        if include {
            let src = source_dir.join(folder);
            if src.is_dir() {
                copied_files += copy_tree(&src, &target_dir.join(folder))?;
            }
        }
    }
    if options.copy_screenshots {
        let src = source_dir.join("screenshots");
        if src.is_dir() {
            copied_files += copy_tree(&src, &target_dir.join("screenshots"))?;
        }
    }

    if let Ok(mut manifest) = PackManifest::load(target_dir) {
        if !new_name.trim().is_empty() {
            manifest.name = new_name.trim().to_string();
            let _ = manifest.save(target_dir);
        }
    }

    Ok(CloneInstanceOutcome {
        target_path: target_dir.display().to_string(),
        copied_files,
    })
}

/// Export workspace as a portable MultiMC / Prism Launcher `.zip` (`instance.cfg` + `mmc-pack.json` + `.minecraft/`).
pub fn export_multimc_zip(
    workspace_dir: &Path,
    output_path: &Path,
    include_saves: bool,
) -> Result<ExportOutcome> {
    let manifest = PackManifest::load(workspace_dir)?;
    let launch = load_instance_settings(workspace_dir);

    let loader_uid = match manifest.loader {
        ModLoader::Fabric => "net.fabricmc.fabric-loader",
        ModLoader::NeoForge => "net.neoforged",
        ModLoader::Forge => "net.minecraftforge",
        ModLoader::Quilt => "org.quiltmc.quilt-loader",
    };

    let mmc_pack = serde_json::json!({
        "formatVersion": 1,
        "components": [
            {
                "cachedName": "Minecraft",
                "important": true,
                "uid": "net.minecraft",
                "version": manifest.mc_version
            },
            {
                "cachedName": manifest.loader.to_string(),
                "uid": loader_uid,
                "version": manifest.loader_version.clone().unwrap_or_else(|| "latest".to_string())
            }
        ]
    });

    let escaped_notes = launch.notes.replace('\n', "\\n");
    let instance_cfg = format!(
        "InstanceType=OneSix\n\
         name={}\n\
         OverrideMemory=true\n\
         MinMemAlloc={}\n\
         MaxMemAlloc={}\n\
         OverrideJavaArgs={}\n\
         JvmArgs={}\n\
         OverrideCommands={}\n\
         PreLaunchCommand={}\n\
         PostExitCommand={}\n\
         MinecraftWinWidth={}\n\
         MinecraftWinHeight={}\n\
         LaunchMaximized={}\n\
         notes={}\n",
        manifest.name,
        launch.min_memory_mb,
        launch.max_memory_mb,
        !launch.jvm_args.trim().is_empty(),
        launch.jvm_args,
        !launch.pre_launch_command.trim().is_empty() || !launch.post_exit_command.trim().is_empty(),
        launch.pre_launch_command,
        launch.post_exit_command,
        launch.window_width,
        launch.window_height,
        launch.start_maximized,
        escaped_notes,
    );

    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let out_file = fs::File::create(output_path)?;
    let mut zip = ZipWriter::new(out_file);
    let options = SimpleFileOptions::default();

    zip.start_file("instance.cfg", options)
        .map_err(std::io::Error::other)?;
    zip.write_all(instance_cfg.as_bytes())?;

    zip.start_file("mmc-pack.json", options)
        .map_err(std::io::Error::other)?;
    zip.write_all(serde_json::to_string_pretty(&mmc_pack)?.as_bytes())?;

    let mut mod_count = 0usize;
    let mut override_files = 0usize;

    let mut dirs = vec![
        "mods",
        "config",
        "defaultconfigs",
        "kubejs",
        "datapacks",
        "resourcepacks",
        "shaderpacks",
    ];
    if include_saves {
        dirs.push("saves");
    }

    for folder in dirs {
        let src = workspace_dir.join(folder);
        if src.is_dir() {
            let (mods_added, other_added) =
                add_dir_to_mmc_zip(&mut zip, workspace_dir, &src, options)?;
            mod_count += mods_added;
            override_files += other_added;
        }
    }

    for root_file in ["pack.toml", "index.toml", "options.txt"] {
        let p = workspace_dir.join(root_file);
        if p.is_file() {
            zip.start_file(format!(".minecraft/{root_file}"), options)
                .map_err(std::io::Error::other)?;
            zip.write_all(&fs::read(&p)?)?;
            override_files += 1;
        }
    }

    zip.finish().map_err(std::io::Error::other)?;

    Ok(ExportOutcome {
        output_path: output_path.display().to_string(),
        mod_count,
        override_files,
    })
}

/// List Minecraft world saves in `<workspace>/saves/`.
pub fn list_instance_worlds(workspace_dir: &Path) -> Result<Vec<WorldSaveInfo>> {
    let saves_dir = workspace_dir.join("saves");
    if !saves_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut worlds = Vec::new();
    for entry in fs::read_dir(&saves_dir)? {
        let entry = entry?;
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let folder_name = entry.file_name().to_string_lossy().to_string();
        let size_bytes = dir_size(&p);
        let modified_epoch = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        worlds.push(WorldSaveInfo {
            folder_name,
            size_bytes,
            modified_epoch,
        });
    }
    worlds.sort_by_key(|w| std::cmp::Reverse(w.modified_epoch));
    Ok(worlds)
}

/// Zip a single world folder from `<workspace>/saves/<world_name>` into `output_zip`.
pub fn backup_world_zip(
    workspace_dir: &Path,
    world_name: &str,
    output_zip: &Path,
) -> Result<String> {
    if world_name.contains("..") || world_name.contains('/') || world_name.contains('\\') {
        return Err(CoreError::Other("Invalid world name.".to_string()));
    }
    let world_dir = workspace_dir.join("saves").join(world_name);
    if !world_dir.is_dir() {
        return Err(CoreError::Other(format!("World `{world_name}` not found.")));
    }
    if let Some(parent) = output_zip.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = fs::File::create(output_zip)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default();
    add_folder_to_zip(&mut zip, &world_dir, world_name, options)?;
    zip.finish().map_err(std::io::Error::other)?;
    Ok(output_zip.display().to_string())
}

/// List resourcepacks or shaderpacks with enabled/disabled status.
pub fn list_instance_assets(workspace_dir: &Path, folder: &str) -> Result<Vec<InstanceAssetInfo>> {
    if !matches!(folder, "resourcepacks" | "shaderpacks") {
        return Err(CoreError::Other(format!("Unsupported asset folder: {folder}")));
    }
    let dir = workspace_dir.join(folder);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in fs::read_dir(&dir)? {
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
        return Err(CoreError::Other(format!("Unsupported asset folder: {folder}")));
    }
    if filename.contains("..") || filename.contains('/') || filename.contains('\\') {
        return Err(CoreError::Other("Invalid asset filename.".to_string()));
    }
    let dir = workspace_dir.join(folder);
    let active = dir.join(filename);
    let disabled = dir.join(format!("{filename}.disabled"));
    if enabled && disabled.is_file() && !active.exists() {
        fs::rename(disabled, active)?;
        return Ok(true);
    }
    if !enabled && active.is_file() && !disabled.exists() {
        fs::rename(active, disabled)?;
        return Ok(true);
    }
    Ok(false)
}

fn copy_tree(src: &Path, dst: &Path) -> Result<usize> {
    fs::create_dir_all(dst)?;
    let mut count = 0usize;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            count += copy_tree(&p, &target)?;
        } else if p.is_file() {
            fs::copy(&p, &target)?;
            count += 1;
        }
    }
    Ok(count)
}

fn dir_size(dir: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total += dir_size(&p);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

fn add_folder_to_zip<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    dir: &Path,
    prefix: &str,
    options: SimpleFileOptions,
) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let zip_path = format!("{prefix}/{name}");
        if p.is_dir() {
            add_folder_to_zip(zip, &p, &zip_path, options)?;
        } else if p.is_file() {
            zip.start_file(zip_path, options)
                .map_err(std::io::Error::other)?;
            zip.write_all(&fs::read(&p)?)?;
        }
    }
    Ok(())
}

fn add_dir_to_mmc_zip<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    workspace_dir: &Path,
    dir: &Path,
    options: SimpleFileOptions,
) -> Result<(usize, usize)> {
    let mut mods = 0usize;
    let mut others = 0usize;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_dir() {
            let (m, o) = add_dir_to_mmc_zip(zip, workspace_dir, &p, options)?;
            mods += m;
            others += o;
        } else if p.is_file() {
            let rel = p
                .strip_prefix(workspace_dir)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            zip.start_file(format!(".minecraft/{rel}"), options)
                .map_err(std::io::Error::other)?;
            zip.write_all(&fs::read(&p)?)?;
            if rel.starts_with("mods/") && rel.ends_with(".jar") {
                mods += 1;
            } else {
                others += 1;
            }
        }
    }
    Ok((mods, others))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::init_pack;
    use tempfile::tempdir;

    #[test]
    fn multimc_instance_settings_clone_export_worlds_and_assets_roundtrip() {
        let src = tempdir().unwrap();
        let dst = tempdir().unwrap();
        init_pack(src.path(), "Original Pack", "1.21.1", ModLoader::Fabric).unwrap();

        // Save JVM & Memory settings
        let cfg = InstanceLaunchSettings {
            min_memory_mb: 2048,
            max_memory_mb: 6144,
            jvm_args: "-XX:+UseZGC -XX:+ZGenerational".to_string(),
            pre_launch_command: "echo pre".to_string(),
            post_exit_command: String::new(),
            window_width: 1280,
            window_height: 720,
            start_maximized: false,
            notes: "Performance pack".to_string(),
        };
        save_instance_settings(src.path(), &cfg).unwrap();
        assert_eq!(load_instance_settings(src.path()), cfg);

        // Create sample world & resourcepack
        fs::create_dir_all(src.path().join("saves/MyWorld")).unwrap();
        fs::write(src.path().join("saves/MyWorld/level.dat"), b"worlddata").unwrap();
        fs::create_dir_all(src.path().join("resourcepacks")).unwrap();
        fs::write(src.path().join("resourcepacks/Faithful.zip"), b"zip").unwrap();

        let worlds = list_instance_worlds(src.path()).unwrap();
        assert_eq!(worlds.len(), 1);
        assert_eq!(worlds[0].folder_name, "MyWorld");

        let backup_zip = dst.path().join("MyWorld.zip");
        backup_world_zip(src.path(), "MyWorld", &backup_zip).unwrap();
        assert!(backup_zip.is_file());

        // Toggle resourcepack
        assert!(toggle_instance_asset(src.path(), "resourcepacks", "Faithful.zip", false).unwrap());
        let assets = list_instance_assets(src.path(), "resourcepacks").unwrap();
        assert_eq!(assets.len(), 1);
        assert!(!assets[0].enabled);

        // Clone instance
        let cloned_dir = dst.path().join("cloned_pack");
        let clone_out = clone_instance(
            src.path(),
            &cloned_dir,
            "Cloned Pack",
            &CloneInstanceOptions::default(),
        )
        .unwrap();
        assert!(clone_out.copied_files >= 3);
        let cloned_manifest = PackManifest::load(&cloned_dir).unwrap();
        assert_eq!(cloned_manifest.name, "Cloned Pack");

        // Export MultiMC / Prism zip
        let mmc_zip = dst.path().join("mmc_export.zip");
        export_multimc_zip(src.path(), &mmc_zip, false).unwrap();
        let file = fs::File::open(&mmc_zip).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        assert!(archive.by_name("instance.cfg").is_ok());
        assert!(archive.by_name("mmc-pack.json").is_ok());
    }
}
