use crate::cache_db::CacheIndex;
use crate::error::Result;
use crate::manifest::{PackLock, PackManifest, StudioMetadata};
use crate::model::{ModLoader, Platform, Side};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishComplianceIssue {
    pub severity: String, // "error" | "warning" | "info"
    pub category: String, // "license" | "hash" | "side" | "metadata" | "markdown"
    pub mod_slug: Option<String>,
    pub file_path: Option<String>,
    pub message: String,
    pub suggestion: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishComplianceReport {
    pub target_format: String,
    pub blocking_errors: usize,
    pub warnings: usize,
    pub issues: Vec<PublishComplianceIssue>,
}

fn is_restrictive_license(lic: Option<&str>) -> bool {
    match lic.map(str::trim).filter(|s| !s.is_empty()) {
        None => true, // unknown license cannot be safely redistributed inside overrides/mods/
        Some(raw) => {
            let lower = raw.to_ascii_lowercase();
            lower == "arr"
                || lower.contains("all-rights-reserved")
                || lower.contains("all rights reserved")
                || lower == "custom"
                || lower == "unknown"
        }
    }
}

/// Pre-publish compliance linter for `.mrpack`, `curseforge`, and `server` exports.
/// Flags ARR/restricted mods bundled under `overrides/mods/`, missing hashes, client-only leaks,
/// missing `pack.toml` author/version/description, and Modrinth Markdown guidelines.
pub fn lint_publish_compliance(
    workspace_dir: &Path,
    target_format: &str,
) -> Result<PublishComplianceReport> {
    let fmt = target_format.trim().to_ascii_lowercase();
    let manifest = PackManifest::load(workspace_dir)?;
    let lock = PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)?;
    let studio = StudioMetadata::load_or_default(workspace_dir);
    let cache = CacheIndex::open_default();

    let mut issues = Vec::new();

    // 1. Metadata completeness
    if manifest.author.trim().is_empty() {
        issues.push(PublishComplianceIssue {
            severity: "warning".to_string(),
            category: "metadata".to_string(),
            mod_slug: None,
            file_path: Some("pack.toml".to_string()),
            message: "pack.toml is missing an `author` field.".to_string(),
            suggestion: Some("Fill in Author in Pack Metadata before publishing.".to_string()),
        });
    }
    if manifest.version.trim().is_empty() {
        issues.push(PublishComplianceIssue {
            severity: "warning".to_string(),
            category: "metadata".to_string(),
            mod_slug: None,
            file_path: Some("pack.toml".to_string()),
            message: "pack.toml is missing a `version` field.".to_string(),
            suggestion: Some("Set a semantic version (e.g. 1.0.0) in pack.toml.".to_string()),
        });
    }
    if manifest.description.trim().is_empty() {
        issues.push(PublishComplianceIssue {
            severity: "warning".to_string(),
            category: "metadata".to_string(),
            mod_slug: None,
            file_path: Some(".studio/metadata.json".to_string()),
            message: "Pack description is empty.".to_string(),
            suggestion: Some("Add a short pack description for Modrinth/CurseForge listings.".to_string()),
        });
    }

    // 2. Per-mod license, hash, and side checks
    for m in &lock.locked_mods {
        if !m.enabled {
            continue;
        }
        let studio_meta = studio.mods.get(&m.slug);
        let cached = cache.as_ref().and_then(|c| c.get_license_meta(&m.project_id));
        let license_id = studio_meta
            .and_then(|s| s.license_id.clone())
            .or_else(|| cached.as_ref().and_then(|(l, _)| l.clone()));
        let allow_dist = studio_meta
            .and_then(|s| s.allow_mod_distribution)
            .or_else(|| cached.as_ref().and_then(|(_, a)| *a));

        let lands_in_overrides_mods =
            m.platform == Platform::CurseForge || m.url.trim().is_empty() || m.sha1.is_none();

        if fmt == "mrpack" && lands_in_overrides_mods {
            let blocked_by_dist = allow_dist == Some(false);
            let blocked_by_lic = is_restrictive_license(license_id.as_deref());
            if blocked_by_dist || blocked_by_lic {
                let reason = if blocked_by_dist {
                    "CurseForge `allowModDistribution` is false".to_string()
                } else {
                    format!(
                        "license is `{}` (cannot legally bundle JAR in overrides/mods/)",
                        license_id.as_deref().unwrap_or("unknown")
                    )
                };
                issues.push(PublishComplianceIssue {
                    severity: "error".to_string(),
                    category: "license".to_string(),
                    mod_slug: Some(m.slug.clone()),
                    file_path: Some(format!("mods/{}", m.filename)),
                    message: format!(
                        "`{}` would be bundled in `overrides/mods/` for .mrpack, but {reason}.",
                        m.name
                    ),
                    suggestion: Some(
                        "Switch this mod to a Modrinth release, verify an open redistribution license, or remove it before publishing on Modrinth."
                            .to_string(),
                    ),
                });
            }
        }

        if m.sha256.as_deref().unwrap_or("").is_empty()
            && m.sha512.as_deref().unwrap_or("").is_empty()
        {
            issues.push(PublishComplianceIssue {
                severity: "warning".to_string(),
                category: "hash".to_string(),
                mod_slug: Some(m.slug.clone()),
                file_path: Some(format!("mods/{}.pw.toml", m.slug)),
                message: format!(
                    "Mod `{}` is missing SHA-256 and SHA-512 hashes.",
                    m.name
                ),
                suggestion: Some("Run Sync or `packwiz refresh` to populate verified hashes.".to_string()),
            });
        }

        if fmt == "server" && m.side != Side::Client {
            let lower = m.slug.to_ascii_lowercase();
            let likely_client = ["iris", "oculus", "sodium", "embeddium", "rubidium", "entity-texture-features", "sound-physics", "xaeros-minimap", "journeymap", "rei", "emi", "jei", "appleskin"]
                .iter()
                .any(|k| lower == *k);
            if likely_client {
                issues.push(PublishComplianceIssue {
                    severity: "warning".to_string(),
                    category: "side".to_string(),
                    mod_slug: Some(m.slug.clone()),
                    file_path: Some(format!("mods/{}.pw.toml", m.slug)),
                    message: format!(
                        "`{}` looks client-only but is marked side=`{}` for server pack export.",
                        m.name, m.side
                    ),
                    suggestion: Some(format!("Mark `{}` as `client` side in Mods.", m.slug)),
                });
            }
        }
    }

    // 3. Server pack client-config leak check
    if fmt == "server" {
        let cfg_dir = workspace_dir.join("config");
        if cfg_dir.is_dir() {
            collect_client_config_leaks(workspace_dir, &cfg_dir, &mut issues);
        }
    }

    // 4. Modrinth Markdown lint (`README.md` + `manifest.description`)
    if fmt == "mrpack" {
        let mut md_sources: Vec<(String, String)> = Vec::new();
        let readme = workspace_dir.join("README.md");
        if let Ok(raw) = std::fs::read_to_string(&readme) {
            md_sources.push(("README.md".to_string(), raw));
        }
        if !manifest.description.trim().is_empty() {
            md_sources.push(("pack.toml description".to_string(), manifest.description.clone()));
        }
        for (src, text) in md_sources {
            lint_modrinth_markdown(&src, &text, &mut issues);
        }
        issues.push(PublishComplianceIssue {
            severity: "info".to_string(),
            category: "markdown".to_string(),
            mod_slug: None,
            file_path: None,
            message: "Modrinth reminder: verify the AI-disclosure checkbox on your Modrinth project page if AI-generated assets or copy were used.".to_string(),
            suggestion: None,
        });
    }

    let blocking_errors = issues.iter().filter(|i| i.severity == "error").count();
    let warnings = issues.iter().filter(|i| i.severity == "warning").count();

    Ok(PublishComplianceReport {
        target_format: fmt,
        blocking_errors,
        warnings,
        issues,
    })
}

fn collect_client_config_leaks(
    root: &Path,
    dir: &Path,
    out: &mut Vec<PublishComplianceIssue>,
) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_client_config_leaks(root, &p, out);
            } else if p.is_file() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if name.ends_with("-client.toml") || name.ends_with("_client.toml") {
                    let rel = p
                        .strip_prefix(root)
                        .unwrap_or(&p)
                        .to_string_lossy()
                        .replace('\\', "/");
                    out.push(PublishComplianceIssue {
                        severity: "warning".to_string(),
                        category: "side".to_string(),
                        mod_slug: None,
                        file_path: Some(rel.clone()),
                        message: format!(
                            "Client-only config `{rel}` will be copied into Server Pack export."
                        ),
                        suggestion: Some(
                            "Keep client-only configs out of dedicated server distributions or ignore on server."
                                .to_string(),
                        ),
                    });
                }
            }
        }
    }
}

fn lint_modrinth_markdown(src: &str, text: &str, out: &mut Vec<PublishComplianceIssue>) {
    if text.contains("![](") {
        out.push(PublishComplianceIssue {
            severity: "warning".to_string(),
            category: "markdown".to_string(),
            mod_slug: None,
            file_path: Some(src.to_string()),
            message: format!("{src} contains an image with empty alt text (`![](url)`)."),
            suggestion: Some("Add descriptive alt text (`![Screenshot description](url)`) for Modrinth accessibility compliance.".to_string()),
        });
    }
    let lower = text.to_ascii_lowercase();
    for bad in ["bit.ly/", "tinyurl.com/", "goo.gl/", "adf.ly/", "t.co/", "is.gd/"] {
        if lower.contains(bad) {
            out.push(PublishComplianceIssue {
                severity: "warning".to_string(),
                category: "markdown".to_string(),
                mod_slug: None,
                file_path: Some(src.to_string()),
                message: format!("{src} contains disallowed/shortened redirect link (`{bad}`)."),
                suggestion: Some("Replace shortened URLs with direct canonical links before submitting to Modrinth.".to_string()),
            });
        }
    }
}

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

    #[test]
    fn publish_compliance_blocks_arr_override_and_flags_modrinth_markdown() {
        let dir = tempdir().unwrap();
        init_pack(dir.path(), "LintPack", "1.21.1", ModLoader::Fabric).unwrap();

        // Add a CurseForge mod with ARR license that would land in overrides/mods/
        let mut lock = PackLock::load_or_empty(dir.path(), "1.21.1", ModLoader::Fabric).unwrap();
        lock.locked_mods.push(crate::manifest::LockedMod {
            name: "ClosedMod".to_string(),
            slug: "closed-mod".to_string(),
            platform: Platform::CurseForge,
            project_id: "12345".to_string(),
            version_id: "999".to_string(),
            version_number: "1.0.0".to_string(),
            side: Side::Both,
            enabled: true,
            filename: "closed-mod.jar".to_string(),
            url: String::new(),
            size: 100,
            sha1: None,
            sha256: None,
            sha512: None,
            required_by: Vec::new(),
        });
        lock.save(dir.path()).unwrap();

        let mut studio = StudioMetadata::load_or_default(dir.path());
        if let Some(m) = studio.mods.get_mut("closed-mod") {
            m.license_id = Some("LicenseRef-All-Rights-Reserved".to_string());
            m.allow_mod_distribution = Some(false);
        }
        studio.save(dir.path()).unwrap();

        std::fs::write(
            dir.path().join("README.md"),
            "Check this ![](https://example.com/img.png) and https://bit.ly/pack\n",
        )
        .unwrap();

        let report = lint_publish_compliance(dir.path(), "mrpack").unwrap();
        assert_eq!(report.blocking_errors, 1);
        assert!(report
            .issues
            .iter()
            .any(|i| i.category == "license" && i.severity == "error"));
        assert!(report
            .issues
            .iter()
            .any(|i| i.category == "markdown" && i.message.contains("empty alt text")));
        assert!(report
            .issues
            .iter()
            .any(|i| i.category == "markdown" && i.message.contains("bit.ly/")));
    }
}
