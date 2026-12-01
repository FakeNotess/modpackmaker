use crate::error::Result;
use crate::manifest::{PackLock, PackManifest};
use crate::model::{ModLoader, Platform, Side};
use serde::Serialize;
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

#[derive(Debug, Clone, Serialize)]
pub struct ExportOutcome {
    pub output_path: String,
    pub mod_count: usize,
    pub override_files: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MrpackIndex {
    format_version: u32,
    game: &'static str,
    version_id: String,
    name: String,
    summary: String,
    files: Vec<MrpackFile>,
    dependencies: serde_json::Map<String, serde_json::Value>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MrpackFile {
    path: String,
    hashes: MrpackHashes,
    env: MrpackEnv,
    downloads: Vec<String>,
    file_size: u64,
}

#[derive(Serialize)]
struct MrpackHashes {
    sha1: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    sha512: Option<String>,
}

#[derive(Serialize)]
struct MrpackEnv {
    client: &'static str,
    server: &'static str,
}

/// Export the workspace as a side-aware Modrinth `.mrpack` archive.
pub fn export_mrpack(
    workspace_dir: &Path,
    output_path: &Path,
    side_filter: Side,
) -> Result<ExportOutcome> {
    let manifest = PackManifest::load(workspace_dir)?;
    let lock = PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)?;

    let mut files = Vec::new();
    let mut cross_platform_jars: Vec<(String, std::path::PathBuf)> = Vec::new();
    for m in &lock.locked_mods {
        if !m.enabled {
            continue;
        }
        let include = !matches!(
            (side_filter, m.side),
            (Side::Client, Side::Server) | (Side::Server, Side::Client)
        );
        if !include {
            continue;
        }
        // Cross-platform CurseForge (or local/unhosted) mods inside a Modrinth pack
        // are bundled under `overrides/mods/` so the exported `.mrpack` stays self-contained.
        if m.platform == Platform::CurseForge || m.url.is_empty() || m.sha1.is_none() {
            let jar_path = workspace_dir.join("mods").join(&m.filename);
            if jar_path.is_file() {
                cross_platform_jars.push((m.filename.clone(), jar_path));
            }
            continue;
        }
        let Some(sha1) = &m.sha1 else {
            continue;
        };

        let (client_env, server_env) = match m.side {
            Side::Client => ("required", "unsupported"),
            Side::Server => ("unsupported", "required"),
            Side::Both => ("required", "required"),
        };

        files.push(MrpackFile {
            path: format!("mods/{}", m.filename),
            hashes: MrpackHashes {
                sha1: sha1.clone(),
                sha512: m.sha512.clone(),
            },
            env: MrpackEnv {
                client: client_env,
                server: server_env,
            },
            downloads: vec![m.url.clone()],
            file_size: m.size,
        });
    }

    let mut deps = serde_json::Map::new();
    deps.insert(
        "minecraft".to_string(),
        serde_json::Value::String(manifest.mc_version.clone()),
    );
    let loader_key = match manifest.loader {
        ModLoader::Fabric => "fabric-loader",
        ModLoader::NeoForge => "neoforge",
        ModLoader::Forge => "forge",
        ModLoader::Quilt => "quilt-loader",
    };
    deps.insert(
        loader_key.to_string(),
        serde_json::Value::String(
            manifest
                .loader_version
                .clone()
                .unwrap_or_else(|| "*".to_string()),
        ),
    );

    let index = MrpackIndex {
        format_version: 1,
        game: "minecraft",
        version_id: manifest.version.clone(),
        name: manifest.name.clone(),
        summary: format!("Exported by Modpack Studio ({side_filter})"),
        files,
        dependencies: deps,
    };

    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let out_file = std::fs::File::create(output_path)?;
    let mut zip = ZipWriter::new(out_file);
    let options = SimpleFileOptions::default();

    zip.start_file("modrinth.index.json", options)
        .map_err(std::io::Error::other)?;
    let index_json = serde_json::to_string_pretty(&index)?;
    zip.write_all(index_json.as_bytes())?;

    // Copy override folders into `overrides/`
    let mut override_dirs = vec!["config", "defaultconfigs", "kubejs", "datapacks"];
    if side_filter != Side::Server {
        override_dirs.push("resourcepacks");
    }

    let mut override_files = 0usize;
    for (filename, jar_path) in &cross_platform_jars {
        zip.start_file(format!("overrides/mods/{filename}"), options)
            .map_err(std::io::Error::other)?;
        zip.write_all(&std::fs::read(jar_path)?)?;
        override_files += 1;
    }
    for dir_name in override_dirs {
        let src_dir = workspace_dir.join(dir_name);
        if src_dir.is_dir() {
            override_files +=
                add_dir_to_zip(&mut zip, workspace_dir, &src_dir, "overrides", options)?;
        }
    }

    zip.finish()
        .map_err(std::io::Error::other)?;

    Ok(ExportOutcome {
        output_path: output_path.display().to_string(),
        mod_count: index.files.len() + cross_platform_jars.len(),
        override_files,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CfManifest {
    minecraft: CfMinecraft,
    manifest_type: &'static str,
    manifest_version: u32,
    name: String,
    version: String,
    author: String,
    files: Vec<CfManifestFile>,
    overrides: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CfMinecraft {
    version: String,
    mod_loaders: Vec<CfModLoader>,
}

#[derive(Serialize)]
struct CfModLoader {
    id: String,
    primary: bool,
}

#[derive(Serialize)]
struct CfManifestFile {
    #[serde(rename = "projectID")]
    project_id: u64,
    #[serde(rename = "fileID")]
    file_id: u64,
    required: bool,
}

/// Export the workspace as a CurseForge modpack `.zip` (`manifest.json` + `overrides/`).
/// CurseForge mods go into `manifest.json`; Modrinth/local jars are bundled under `overrides/mods/`.
pub fn export_curseforge_zip(
    workspace_dir: &Path,
    output_path: &Path,
    side_filter: Side,
) -> Result<ExportOutcome> {
    let manifest = PackManifest::load(workspace_dir)?;
    let lock = PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)?;

    let mut cf_files = Vec::new();
    let mut override_jars = Vec::new();

    for m in &lock.locked_mods {
        if !m.enabled {
            continue;
        }
        let include = !matches!(
            (side_filter, m.side),
            (Side::Client, Side::Server) | (Side::Server, Side::Client)
        );
        if !include {
            continue;
        }

        if m.platform == Platform::CurseForge {
            if let (Ok(pid), Ok(fid)) = (m.project_id.parse::<u64>(), m.version_id.parse::<u64>()) {
                cf_files.push(CfManifestFile {
                    project_id: pid,
                    file_id: fid,
                    required: true,
                });
                continue;
            }
        }
        let jar_path = workspace_dir.join("mods").join(&m.filename);
        if jar_path.is_file() {
            override_jars.push((m.filename.clone(), jar_path));
        }
    }

    let loader_prefix = match manifest.loader {
        ModLoader::Fabric => "fabric",
        ModLoader::NeoForge => "neoforge",
        ModLoader::Forge => "forge",
        ModLoader::Quilt => "quilt",
    };
    let loader_id = match &manifest.loader_version {
        Some(v) if !v.trim().is_empty() => format!("{loader_prefix}-{v}"),
        _ => format!("{loader_prefix}-latest"),
    };

    let cf_manifest = CfManifest {
        minecraft: CfMinecraft {
            version: manifest.mc_version.clone(),
            mod_loaders: vec![CfModLoader {
                id: loader_id,
                primary: true,
            }],
        },
        manifest_type: "minecraftModpack",
        manifest_version: 1,
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        author: if manifest.author.is_empty() {
            "Modpack Studio".to_string()
        } else {
            manifest.author.clone()
        },
        files: cf_files,
        overrides: "overrides",
    };

    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let out_file = std::fs::File::create(output_path)?;
    let mut zip = ZipWriter::new(out_file);
    let options = SimpleFileOptions::default();

    zip.start_file("manifest.json", options)
        .map_err(std::io::Error::other)?;
    zip.write_all(serde_json::to_string_pretty(&cf_manifest)?.as_bytes())?;

    let mut override_files = 0usize;
    for (filename, jar_path) in &override_jars {
        zip.start_file(format!("overrides/mods/{filename}"), options)
            .map_err(std::io::Error::other)?;
        zip.write_all(&std::fs::read(jar_path)?)?;
        override_files += 1;
    }

    let mut override_dirs = vec!["config", "defaultconfigs", "kubejs", "datapacks"];
    if side_filter != Side::Server {
        override_dirs.push("resourcepacks");
    }
    for dir_name in override_dirs {
        let src_dir = workspace_dir.join(dir_name);
        if src_dir.is_dir() {
            override_files +=
                add_dir_to_zip(&mut zip, workspace_dir, &src_dir, "overrides", options)?;
        }
    }

    zip.finish()
        .map_err(std::io::Error::other)?;

    Ok(ExportOutcome {
        output_path: output_path.display().to_string(),
        mod_count: cf_manifest.files.len() + override_jars.len(),
        override_files,
    })
}

/// Export a ready-to-run standalone server pack folder containing only server-compatible mods,
/// `config/`, `defaultconfigs/`, `kubejs/`, `datapacks/`, and `eula.txt`.
pub fn export_server_pack(workspace_dir: &Path, output_dir: &Path) -> Result<ExportOutcome> {
    let manifest = PackManifest::load(workspace_dir)?;
    let lock = PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)?;

    let out_mods = output_dir.join("mods");
    std::fs::create_dir_all(&out_mods)?;

    let mut mod_count = 0usize;
    for m in &lock.locked_mods {
        if !m.enabled || m.side == Side::Client {
            continue;
        }
        let src = workspace_dir.join("mods").join(&m.filename);
        if src.is_file() {
            std::fs::copy(&src, out_mods.join(&m.filename))?;
            mod_count += 1;
        }
    }

    let mut override_files = 0usize;
    for dir_name in ["config", "defaultconfigs", "kubejs", "datapacks"] {
        let src_dir = workspace_dir.join(dir_name);
        if src_dir.is_dir() {
            override_files += copy_tree(&src_dir, &output_dir.join(dir_name))?;
        }
    }

    std::fs::write(output_dir.join("eula.txt"), "eula=true\n")?;

    Ok(ExportOutcome {
        output_path: output_dir.display().to_string(),
        mod_count,
        override_files,
    })
}

/// Generate `MODLIST.md` in `workspace_dir` listing all mods with version, side, and platform link.
pub fn generate_modlist_markdown(workspace_dir: &Path) -> Result<String> {
    let manifest = PackManifest::load(workspace_dir)?;
    let lock = PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)?;
    let lock_map: std::collections::HashMap<&str, _> = lock
        .locked_mods
        .iter()
        .map(|m| (m.project_id.as_str(), m))
        .collect();

    let mut md = format!(
        "# {} — Modlist\n\n- **Minecraft:** {}\n- **Loader:** {}\n- **Mods:** {}\n\n| Mod | Version | Side | Platform |\n| --- | --- | --- | --- |\n",
        manifest.name,
        manifest.mc_version,
        manifest.loader,
        manifest.mods.len()
    );

    for m in &manifest.mods {
        let ver = lock_map
            .get(m.project_id.as_str())
            .map(|l| l.version_number.as_str())
            .unwrap_or("—");
        let url = match m.platform {
            Platform::Modrinth => format!("https://modrinth.com/mod/{}", m.slug),
            Platform::CurseForge => format!("https://www.curseforge.com/minecraft/mc-mods/{}", m.slug),
        };
        let status = if m.enabled { "" } else { " *(disabled)*" };
        md.push_str(&format!(
            "| [{}]({}){} | `{}` | {} | {} |\n",
            m.name, url, status, ver, m.side, m.platform
        ));
    }

    std::fs::write(workspace_dir.join("MODLIST.md"), &md)?;
    Ok(md)
}

/// Generate `CHANGELOG.md` in `workspace_dir` comparing current mods against a saved snapshot.
pub fn generate_changelog_markdown(workspace_dir: &Path, snapshot_id: &str) -> Result<String> {
    let manifest = PackManifest::load(workspace_dir)?;
    let diff = crate::snapshot::diff_snapshot(workspace_dir, snapshot_id)?;

    let mut md = format!(
        "# {} v{} — Changelog\n\n*Compared against snapshot `{}`*\n\n",
        manifest.name, manifest.version, snapshot_id
    );
    if !diff.added.is_empty() {
        md.push_str("## Added\n");
        for a in &diff.added {
            md.push_str(&format!("- {a}\n"));
        }
        md.push('\n');
    }
    if !diff.changed.is_empty() {
        md.push_str("## Updated\n");
        for c in &diff.changed {
            md.push_str(&format!("- {c}\n"));
        }
        md.push('\n');
    }
    if !diff.removed.is_empty() {
        md.push_str("## Removed\n");
        for r in &diff.removed {
            md.push_str(&format!("- {r}\n"));
        }
        md.push('\n');
    }
    if diff.added.is_empty() && diff.changed.is_empty() && diff.removed.is_empty() {
        md.push_str("No mod changes since this snapshot.\n");
    }

    std::fs::write(workspace_dir.join("CHANGELOG.md"), &md)?;
    Ok(md)
}

fn copy_tree(src: &Path, dst: &Path) -> Result<usize> {
    std::fs::create_dir_all(dst)?;
    let mut count = 0usize;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            count += copy_tree(&path, &target)?;
        } else if path.is_file() {
            std::fs::copy(&path, &target)?;
            count += 1;
        }
    }
    Ok(count)
}

fn add_dir_to_zip<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    workspace_dir: &Path,
    dir: &Path,
    prefix: &str,
    options: SimpleFileOptions,
) -> Result<usize> {
    let mut count = 0usize;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            count += add_dir_to_zip(zip, workspace_dir, &path, prefix, options)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(workspace_dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let zip_path = format!("{prefix}/{rel}");
            zip.start_file(zip_path, options)
                .map_err(std::io::Error::other)?;
            let bytes = std::fs::read(&path)?;
            zip.write_all(&bytes)?;
            count += 1;
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::init_pack;
    use tempfile::tempdir;

    #[test]
    fn export_mrpack_creates_valid_zip() {
        let dir = tempdir().unwrap();
        init_pack(dir.path(), "ExportTest", "1.21.1", ModLoader::Fabric).unwrap();
        std::fs::create_dir_all(dir.path().join("config")).unwrap();
        std::fs::write(dir.path().join("config/test.toml"), "ok = true\n").unwrap();

        let out_zip = dir.path().join("out.mrpack");
        let outcome = export_mrpack(dir.path(), &out_zip, Side::Both).unwrap();
        assert_eq!(outcome.override_files, 1);
        assert!(out_zip.exists());
    }
}
