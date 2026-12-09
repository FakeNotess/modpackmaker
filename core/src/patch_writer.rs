use crate::error::{CoreError, Result};
use crate::jar_index::McDataLayout;
use crate::manifest::PackManifest;
use crate::model::ModLoader;
use crate::snapshot::create_snapshot;
use crate::workspace::write_workspace_file;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchPreview {
    pub relative_path: String,
    pub before: String,
    pub after: String,
    pub is_new: bool,
    pub unified_diff: String,
    pub applied: bool,
}

/// Detect whether KubeJS is present in `workspace_dir` (either `kubejs/` exists or a kubejs JAR is installed).
pub fn has_kubejs(workspace_dir: &Path) -> bool {
    if workspace_dir.join("kubejs").is_dir() {
        return true;
    }
    let mods = workspace_dir.join("mods");
    if let Ok(entries) = fs::read_dir(mods) {
        for e in entries.flatten() {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            if n.contains("kubejs") && n.ends_with(".jar") {
                return true;
            }
        }
    }
    false
}

/// Resolve the managed datapack data root (`kubejs/data` if KubeJS is installed,
/// otherwise `datapacks/modpack_studio_overrides/data`) and ensure `pack.mcmeta` exists when writing.
pub fn managed_datapack_rel_path(workspace_dir: &Path, data_subpath: &str) -> String {
    let clean = data_subpath.trim_start_matches('/').trim_start_matches("data/");
    if has_kubejs(workspace_dir) {
        format!("kubejs/data/{clean}")
    } else {
        format!("datapacks/modpack_studio_overrides/data/{clean}")
    }
}

/// Resolve the managed KubeJS server script path (`kubejs/server_scripts/studio_<lens>.js`).
pub fn managed_kubejs_script_rel_path(lens: &str) -> String {
    let safe: String = lens
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect();
    format!("kubejs/server_scripts/studio_{safe}.js")
}

/// Ensure `datapacks/modpack_studio_overrides/pack.mcmeta` exists with exact `pack_format` for the pack's MC version.
pub fn ensure_studio_datapack_mcmeta(workspace_dir: &Path, layout: &McDataLayout) -> Result<()> {
    let mcmeta = workspace_dir
        .join("datapacks")
        .join("modpack_studio_overrides")
        .join("pack.mcmeta");
    if !mcmeta.is_file() {
        if let Some(parent) = mcmeta.parent() {
            fs::create_dir_all(parent)?;
        }
        let raw = serde_json::json!({
            "pack": {
                "pack_format": layout.pack_format,
                "description": "Modpack Studio managed overrides (non-destructive)"
            }
        });
        fs::write(&mcmeta, serde_json::to_string_pretty(&raw)?)?;
    }
    Ok(())
}

/// Compute a simple line-based unified diff between `before` and `after`.
pub fn build_unified_diff(rel_path: &str, before: &str, after: &str) -> String {
    let mut out = format!("--- a/{rel_path}\n+++ b/{rel_path}\n");
    let old_lines: Vec<&str> = before.lines().collect();
    let new_lines: Vec<&str> = after.lines().collect();
    let max_len = old_lines.len().max(new_lines.len());
    for i in 0..max_len {
        let o = old_lines.get(i).copied();
        let n = new_lines.get(i).copied();
        match (o, n) {
            (Some(a), Some(b)) if a == b => {
                out.push_str(&format!(" {a}\n"));
            }
            (Some(a), Some(b)) => {
                out.push_str(&format!("-{a}\n+{b}\n"));
            }
            (Some(a), None) => out.push_str(&format!("-{a}\n")),
            (None, Some(b)) => out.push_str(&format!("+{b}\n")),
            (None, None) => {}
        }
    }
    out
}

/// Write or preview a managed patch file. Always calls `snapshot::create_snapshot` before writing
/// unless `skip_snapshot == true` or `dry_run == true`.
pub fn apply_managed_patch(
    workspace_dir: &Path,
    relative_path: &str,
    new_content: &str,
    snapshot_label: &str,
    dry_run: bool,
    skip_snapshot: bool,
) -> Result<PatchPreview> {
    if relative_path.contains("..") {
        return Err(CoreError::Other(format!(
            "Invalid patch relative path: {relative_path}"
        )));
    }
    let full = workspace_dir.join(relative_path);
    let is_new = !full.is_file();
    let before = if is_new {
        String::new()
    } else {
        fs::read_to_string(&full).unwrap_or_default()
    };
    let unified_diff = build_unified_diff(relative_path, &before, new_content);

    if dry_run {
        return Ok(PatchPreview {
            relative_path: relative_path.to_string(),
            before,
            after: new_content.to_string(),
            is_new,
            unified_diff,
            applied: false,
        });
    }

    if !skip_snapshot {
        let _ = create_snapshot(workspace_dir, snapshot_label);
    }

    if relative_path.starts_with("datapacks/modpack_studio_overrides/") {
        let manifest = PackManifest::load(workspace_dir).ok();
        let mc = manifest
            .as_ref()
            .map(|m| m.mc_version.as_str())
            .unwrap_or("1.21.1");
        let loader = manifest
            .as_ref()
            .map(|m| m.loader)
            .unwrap_or(ModLoader::Fabric);
        let layout = McDataLayout::for_version(mc, loader);
        ensure_studio_datapack_mcmeta(workspace_dir, &layout)?;
    }

    write_workspace_file(workspace_dir, relative_path, new_content)?;

    Ok(PatchPreview {
        relative_path: relative_path.to_string(),
        before,
        after: new_content.to_string(),
        is_new,
        unified_diff,
        applied: true,
    })
}

/// Append a managed snippet block into `kubejs/server_scripts/studio_<lens>.js` without clobbering user scripts.
pub fn append_managed_kubejs_block(
    workspace_dir: &Path,
    lens: &str,
    block_comment: &str,
    code_block: &str,
    dry_run: bool,
    skip_snapshot: bool,
) -> Result<PatchPreview> {
    let rel = managed_kubejs_script_rel_path(lens);
    let full = workspace_dir.join(&rel);
    let existing = if full.is_file() {
        fs::read_to_string(&full).unwrap_or_default()
    } else {
        format!(
            "// Managed by Modpack Studio ({lens} lens) — safe to edit or roll back via Backups.\n\n"
        )
    };
    let mut next = existing.trim_end().to_string();
    if !next.is_empty() {
        next.push_str("\n\n");
    }
    next.push_str(&format!("// {block_comment}\n{code_block}\n"));

    apply_managed_patch(
        workspace_dir,
        &rel,
        &next,
        &format!("pre_tweak_{lens}"),
        dry_run,
        skip_snapshot,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::init_pack;
    use crate::snapshot::list_snapshots;
    use tempfile::tempdir;

    #[test]
    fn patch_writer_auto_creates_pack_mcmeta_and_snapshot_before_write() {
        let dir = tempdir().unwrap();
        init_pack(dir.path(), "PatchPack", "1.20.1", ModLoader::Forge).unwrap();

        let rel = managed_datapack_rel_path(dir.path(), "forge/tags/items/ingots/tin.json");
        assert!(rel.starts_with("datapacks/modpack_studio_overrides/data/"));

        // Dry run does not write or snapshot
        let dry = apply_managed_patch(
            dir.path(),
            &rel,
            r#"{"replace":false,"values":["mod:tin"]}"#,
            "pre_tag",
            true,
            false,
        )
        .unwrap();
        assert!(!dry.applied);
        assert!(!dir.path().join(&rel).exists());

        // Real write creates snapshot + pack.mcmeta with pack_format 15 for MC 1.20.1
        let written = apply_managed_patch(
            dir.path(),
            &rel,
            r#"{"replace":false,"values":["mod:tin"]}"#,
            "pre_tag",
            false,
            false,
        )
        .unwrap();
        assert!(written.applied);
        assert!(dir.path().join(&rel).is_file());
        let mcmeta = fs::read_to_string(
            dir.path()
                .join("datapacks/modpack_studio_overrides/pack.mcmeta"),
        )
        .unwrap();
        assert!(mcmeta.contains("\"pack_format\": 15"));
        assert!(!list_snapshots(dir.path()).unwrap().is_empty());
    }
}
