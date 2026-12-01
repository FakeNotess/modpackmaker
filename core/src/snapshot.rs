use crate::error::{CoreError, Result};
use crate::manifest::{
    INDEX_FILENAME, MANIFEST_FILENAME, STUDIO_METADATA_FILENAME, PackLock, PackManifest,
};
use crate::sync::sync_mods_dir;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const SNAPSHOT_DIR: &str = ".studio/snapshots";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotInfo {
    pub id: String,
    pub label: String,
    pub created_at_epoch: u64,
    pub mod_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotDiff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiffEntry {
    pub relative_path: String,
    pub status: String, // "added" | "removed" | "modified"
    pub before: String,
    pub after: String,
}

/// Compare `config/` and `kubejs/` text files between a saved snapshot and the current workspace.
pub fn diff_snapshot_files(workspace_dir: &Path, snapshot_id: &str) -> Result<Vec<FileDiffEntry>> {
    let snap_overrides = snapshots_root(workspace_dir)
        .join(snapshot_id)
        .join("overrides");

    let mut snap_files = std::collections::BTreeMap::new();
    if snap_overrides.is_dir() {
        collect_text_files(&snap_overrides, &snap_overrides, &mut snap_files)?;
    }

    let mut cur_files = std::collections::BTreeMap::new();
    for folder in ["config", "kubejs"] {
        let dir = workspace_dir.join(folder);
        if dir.is_dir() {
            collect_text_files(workspace_dir, &dir, &mut cur_files)?;
        }
    }

    let mut diffs = Vec::new();
    for (rel, cur_text) in &cur_files {
        match snap_files.get(rel) {
            None => diffs.push(FileDiffEntry {
                relative_path: rel.clone(),
                status: "added".to_string(),
                before: String::new(),
                after: cur_text.clone(),
            }),
            Some(old_text) if old_text != cur_text => diffs.push(FileDiffEntry {
                relative_path: rel.clone(),
                status: "modified".to_string(),
                before: old_text.clone(),
                after: cur_text.clone(),
            }),
            _ => {}
        }
    }
    for (rel, old_text) in &snap_files {
        if !cur_files.contains_key(rel) {
            diffs.push(FileDiffEntry {
                relative_path: rel.clone(),
                status: "removed".to_string(),
                before: old_text.clone(),
                after: String::new(),
            });
        }
    }

    Ok(diffs)
}

fn collect_text_files(
    root: &Path,
    dir: &Path,
    out: &mut std::collections::BTreeMap<String, String>,
) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_text_files(root, &path, out)?;
        } else if path.is_file() {
            let meta = entry.metadata()?;
            if meta.len() > 512 * 1024 {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&path) {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, text);
            }
        }
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else if path.is_file() {
            std::fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

/// Compare a saved snapshot's `pack.lock` against the current workspace `pack.lock`.
pub fn diff_snapshot(workspace_dir: &Path, snapshot_id: &str) -> Result<SnapshotDiff> {
    let snap_dir = snapshots_root(workspace_dir).join(snapshot_id);
    if !snap_dir.is_dir() {
        return Err(CoreError::Other(format!(
            "Snapshot `{snapshot_id}` not found"
        )));
    }
    let current_manifest = PackManifest::load(workspace_dir)?;
    let current_lock =
        PackLock::load_or_empty(workspace_dir, &current_manifest.mc_version, current_manifest.loader)?;

    let snap_lock = PackLock::load_or_empty(
        &snap_dir,
        &current_manifest.mc_version,
        current_manifest.loader,
    )
    .unwrap_or(PackLock {
        mc_version: current_manifest.mc_version,
        loader: current_manifest.loader,
        locked_mods: Vec::new(),
    });

    let snap_map: std::collections::HashMap<_, _> = snap_lock
        .locked_mods
        .iter()
        .map(|m| (m.project_id.as_str(), m))
        .collect();
    let cur_map: std::collections::HashMap<_, _> = current_lock
        .locked_mods
        .iter()
        .map(|m| (m.project_id.as_str(), m))
        .collect();

    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut changed = Vec::new();

    for (id, cur) in &cur_map {
        match snap_map.get(id) {
            None => added.push(format!("{} ({})", cur.name, cur.version_number)),
            Some(old) if old.version_id != cur.version_id => changed.push(format!(
                "{}: {} -> {}",
                cur.name, old.version_number, cur.version_number
            )),
            _ => {}
        }
    }
    for (id, old) in &snap_map {
        if !cur_map.contains_key(id) {
            removed.push(format!("{} ({})", old.name, old.version_number));
        }
    }

    Ok(SnapshotDiff {
        added,
        removed,
        changed,
    })
}

#[derive(Debug, Serialize, Deserialize)]
struct SnapshotMeta {
    id: String,
    label: String,
    created_at_epoch: u64,
    mod_count: usize,
}

fn snapshots_root(workspace_dir: &Path) -> PathBuf {
    workspace_dir.join(SNAPSHOT_DIR)
}

/// Save a lightweight snapshot of `pack.toml` and `pack.lock` before edits.
pub fn create_snapshot(workspace_dir: &Path, label: &str) -> Result<SnapshotInfo> {
    let manifest = PackManifest::load(workspace_dir)?;
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let safe_label: String = label
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let id = format!("{epoch}_{safe_label}");
    let dir = snapshots_root(workspace_dir).join(&id);
    std::fs::create_dir_all(&dir)?;

    std::fs::copy(
        PackManifest::path_in(workspace_dir),
        dir.join(MANIFEST_FILENAME),
    )?;
    let index_src = PackLock::index_path_in(workspace_dir);
    if index_src.is_file() {
        std::fs::copy(index_src, dir.join(INDEX_FILENAME))?;
    }
    let meta_src = workspace_dir.join(STUDIO_METADATA_FILENAME);
    if meta_src.is_file() {
        let meta_dst = dir.join(STUDIO_METADATA_FILENAME);
        if let Some(parent) = meta_dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(meta_src, meta_dst)?;
    }
    // Snapshot packwiz `.pw.toml` metafiles in `mods/`
    let mods_src = workspace_dir.join("mods");
    if mods_src.is_dir() {
        let mods_dst = dir.join("mods");
        if let Ok(entries) = std::fs::read_dir(&mods_src) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.ends_with(".pw.toml") {
                    std::fs::create_dir_all(&mods_dst)?;
                    let _ = std::fs::copy(entry.path(), mods_dst.join(name));
                }
            }
        }
    }

    // Snapshot config/ and kubejs/ overrides for side-by-side diffing and rollback
    let overrides_dst = dir.join("overrides");
    for folder in ["config", "kubejs"] {
        let src = workspace_dir.join(folder);
        if src.is_dir() {
            let _ = copy_dir_recursive(&src, &overrides_dst.join(folder));
        }
    }

    let info = SnapshotInfo {
        id: id.clone(),
        label: label.to_string(),
        created_at_epoch: epoch,
        mod_count: manifest.mods.len(),
    };
    let meta = SnapshotMeta {
        id: info.id.clone(),
        label: info.label.clone(),
        created_at_epoch: info.created_at_epoch,
        mod_count: info.mod_count,
    };
    std::fs::write(dir.join("meta.json"), serde_json::to_string_pretty(&meta)?)?;
    Ok(info)
}

/// List available snapshots in `workspace_dir`, newest first.
pub fn list_snapshots(workspace_dir: &Path) -> Result<Vec<SnapshotInfo>> {
    let root = snapshots_root(workspace_dir);
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in std::fs::read_dir(&root)? {
        let entry = entry?;
        if !entry.path().is_dir() {
            continue;
        }
        let meta_path = entry.path().join("meta.json");
        if meta_path.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&meta_path) {
                if let Ok(meta) = serde_json::from_str::<SnapshotMeta>(&raw) {
                    items.push(SnapshotInfo {
                        id: meta.id,
                        label: meta.label,
                        created_at_epoch: meta.created_at_epoch,
                        mod_count: meta.mod_count,
                    });
                }
            }
        }
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.created_at_epoch));
    Ok(items)
}

/// Roll back `pack.toml` and `pack.lock` to a saved snapshot and re-sync `mods/`.
pub async fn rollback_snapshot(workspace_dir: &Path, snapshot_id: &str) -> Result<SnapshotInfo> {
    let snap_dir = snapshots_root(workspace_dir).join(snapshot_id);
    if !snap_dir.is_dir() {
        return Err(CoreError::Other(format!(
            "Snapshot `{snapshot_id}` not found"
        )));
    }

    let current_manifest = PackManifest::load(workspace_dir).ok();
    let current_lock = current_manifest
        .as_ref()
        .and_then(|m| PackLock::load_or_empty(workspace_dir, &m.mc_version, m.loader).ok());

    let snap_manifest_path = snap_dir.join(MANIFEST_FILENAME);
    let snap_index_path = snap_dir.join(INDEX_FILENAME);
    let snap_studio_meta = snap_dir.join(STUDIO_METADATA_FILENAME);

    std::fs::copy(&snap_manifest_path, PackManifest::path_in(workspace_dir))?;
    if snap_index_path.is_file() {
        std::fs::copy(&snap_index_path, PackLock::index_path_in(workspace_dir))?;
    }
    if snap_studio_meta.is_file() {
        let dst = workspace_dir.join(STUDIO_METADATA_FILENAME);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&snap_studio_meta, dst)?;
    }
    // Restore `.pw.toml` metafiles in `mods/`
    let ws_mods = workspace_dir.join("mods");
    if ws_mods.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&ws_mods) {
            for entry in entries.flatten() {
                if entry.file_name().to_string_lossy().ends_with(".pw.toml") {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
    let snap_mods = snap_dir.join("mods");
    if snap_mods.is_dir() {
        std::fs::create_dir_all(&ws_mods)?;
        if let Ok(entries) = std::fs::read_dir(&snap_mods) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.ends_with(".pw.toml") {
                    let _ = std::fs::copy(entry.path(), ws_mods.join(name));
                }
            }
        }
    }
    // Restore `config/` and `kubejs/` overrides if captured in snapshot
    let snap_overrides = snap_dir.join("overrides");
    for folder in ["config", "kubejs"] {
        let src = snap_overrides.join(folder);
        if src.is_dir() {
            let _ = copy_dir_recursive(&src, &workspace_dir.join(folder));
        }
    }

    let restored_manifest = PackManifest::load(workspace_dir)?;
    let restored_lock = PackLock::load_or_empty(
        workspace_dir,
        &restored_manifest.mc_version,
        restored_manifest.loader,
    )?;

    // Remove managed jars that were in current_lock but are not in restored_lock
    if let Some(prev_lock) = current_lock {
        let keep: HashSet<String> = restored_lock
            .locked_mods
            .iter()
            .map(|m| m.filename.clone())
            .collect();
        let mods_dir = workspace_dir.join("mods");
        for old in prev_lock.locked_mods {
            if !keep.contains(&old.filename) {
                for candidate in [
                    mods_dir.join(&old.filename),
                    mods_dir.join(format!("{}.disabled", old.filename)),
                ] {
                    if candidate.exists() {
                        let _ = std::fs::remove_file(candidate);
                    }
                }
            }
        }
    }

    sync_mods_dir(workspace_dir, &restored_lock).await?;

    let meta_raw = std::fs::read_to_string(snap_dir.join("meta.json"))?;
    let meta: SnapshotMeta = serde_json::from_str(&meta_raw)?;
    Ok(SnapshotInfo {
        id: meta.id,
        label: meta.label,
        created_at_epoch: meta.created_at_epoch,
        mod_count: meta.mod_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::init_pack;
    use crate::model::ModLoader;
    use tempfile::tempdir;

    #[test]
    fn create_and_list_snapshots() {
        let dir = tempdir().unwrap();
        init_pack(dir.path(), "SnapPack", "1.21.1", ModLoader::Fabric).unwrap();
        let s1 = create_snapshot(dir.path(), "before_add").unwrap();
        let list = list_snapshots(dir.path()).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, s1.id);
    }
}
