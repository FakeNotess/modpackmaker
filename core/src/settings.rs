use crate::error::Result;
use crate::model::Side;
use crate::server_runner::cleanup_runner_temp_files;
use crate::snapshot::list_snapshots;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Persistent user preferences stored under the OS config directory (`settings.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub curseforge_api_key: String,
    #[serde(default)]
    pub default_side: Side,
    #[serde(default = "default_font_size")]
    pub editor_font_size: u8,
    #[serde(default = "default_auto")]
    pub preferred_editor: String,
    #[serde(default = "default_auto")]
    pub preferred_launcher: String,
    #[serde(default = "default_auto")]
    pub preferred_git_client: String,
    #[serde(default = "default_rcon_port")]
    pub rcon_port: u16,
    #[serde(default)]
    pub rcon_password: String,
}

fn default_font_size() -> u8 {
    12
}

fn default_auto() -> String {
    "auto".to_string()
}

fn default_rcon_port() -> u16 {
    25575
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            curseforge_api_key: String::new(),
            default_side: Side::Both,
            editor_font_size: default_font_size(),
            preferred_editor: default_auto(),
            preferred_launcher: default_auto(),
            preferred_git_client: default_auto(),
            rcon_port: default_rcon_port(),
            rcon_password: String::new(),
        }
    }
}

impl AppSettings {
    pub fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("modpack-studio").join("settings.toml"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        if !path.is_file() {
            return Self::default();
        }
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| toml::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let Some(path) = Self::path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let raw = toml::to_string_pretty(self)?;
        std::fs::write(path, raw)?;
        Ok(())
    }
}

/// Clear all cached `.jar` files and reset the SQLite cache index.
pub fn clear_jar_cache() -> Result<usize> {
    let Some(cache_root) = dirs::cache_dir().map(|d| d.join("modpack-studio")) else {
        return Ok(0);
    };
    let jars_dir = cache_root.join("jars");
    let mut removed = 0usize;
    if jars_dir.is_dir() {
        for entry in std::fs::read_dir(&jars_dir)? {
            let entry = entry?;
            if entry.path().is_file() && std::fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
    }
    let db = cache_root.join("cache_index.sqlite");
    if db.is_file() {
        let _ = std::fs::remove_file(db);
    }
    Ok(removed)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StorageBreakdown {
    pub jar_cache_bytes: u64,
    pub jar_cache_files: usize,
    pub server_runners_bytes: u64,
    pub server_runners_count: usize,
    pub runner_temp_junk_bytes: u64,
    pub java_runtimes_bytes: u64,
    pub java_runtimes_count: usize,
    pub workspace_snapshots_bytes: u64,
    pub workspace_snapshots_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurgeResult {
    pub scope: String,
    pub freed_bytes: u64,
    pub removed_items: usize,
    pub breakdown: StorageBreakdown,
}

fn dir_size_and_files(dir: &Path) -> (u64, usize) {
    if !dir.exists() {
        return (0, 0);
    }
    if dir.is_file() {
        let sz = dir.metadata().map(|m| m.len()).unwrap_or(0);
        return (sz, 1);
    }
    let mut bytes = 0u64;
    let mut files = 0usize;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let (b, f) = dir_size_and_files(&p);
                bytes += b;
                files += f;
            } else if let Ok(meta) = p.metadata() {
                bytes += meta.len();
                files += 1;
            }
        }
    }
    (bytes, files)
}

fn data_local_app_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("modpack-studio")
}

/// Inspect disk usage across all Modpack Studio caches, managed server runners,
/// downloaded Java runtimes, transient runner junk, and active workspace snapshots.
pub fn get_storage_breakdown(workspace_dir: Option<&Path>) -> StorageBreakdown {
    let mut out = StorageBreakdown::default();

    if let Some(cache_root) = dirs::cache_dir().map(|d| d.join("modpack-studio")) {
        let (b, f) = dir_size_and_files(&cache_root);
        out.jar_cache_bytes = b;
        out.jar_cache_files = f;
    }

    let local_root = data_local_app_dir();
    let runners_dir = local_root.join("server-runners");
    if runners_dir.is_dir() {
        let (b, _) = dir_size_and_files(&runners_dir);
        out.server_runners_bytes = b;
        if let Ok(entries) = std::fs::read_dir(&runners_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    out.server_runners_count += 1;
                    for sub in ["world", "logs", "crash-reports", "mods"] {
                        let (jb, _) = dir_size_and_files(&p.join(sub));
                        out.runner_temp_junk_bytes += jb;
                    }
                }
            }
        }
    }

    let runtimes_dir = local_root.join("runtimes");
    if runtimes_dir.is_dir() {
        let (b, _) = dir_size_and_files(&runtimes_dir);
        out.java_runtimes_bytes = b;
        if let Ok(entries) = std::fs::read_dir(&runtimes_dir) {
            out.java_runtimes_count = entries.flatten().filter(|e| e.path().is_dir()).count();
        }
    }

    if let Some(ws) = workspace_dir {
        let snap_dir = ws.join(".studio").join("snapshots");
        if snap_dir.is_dir() {
            let (b, _) = dir_size_and_files(&snap_dir);
            out.workspace_snapshots_bytes = b;
            out.workspace_snapshots_count = list_snapshots(ws).map(|v| v.len()).unwrap_or(0);
        }
    }

    out.total_bytes = out.jar_cache_bytes
        + out.server_runners_bytes
        + out.java_runtimes_bytes
        + out.workspace_snapshots_bytes;
    out
}

/// Purge leftover/cached files for `scope`:
/// `"temp_junk"`, `"jar_cache"`, `"server_runners"`, `"java_runtimes"`, `"old_snapshots"`, or `"all_leftovers"`.
pub fn purge_storage(scope: &str, workspace_dir: Option<&Path>) -> Result<PurgeResult> {
    let before = get_storage_breakdown(workspace_dir);
    let mut removed_items = 0usize;
    let local_root = data_local_app_dir();
    let runners_dir = local_root.join("server-runners");
    let runtimes_dir = local_root.join("runtimes");

    let purge_temp_junk = |removed: &mut usize| {
        if let Ok(entries) = std::fs::read_dir(&runners_dir) {
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    cleanup_runner_temp_files(&entry.path());
                    *removed += 1;
                }
            }
        }
    };

    let purge_old_snapshots = |removed: &mut usize| {
        if let Some(ws) = workspace_dir {
            if let Ok(snaps) = list_snapshots(ws) {
                // Keep the 3 most recent snapshots, delete older ones
                for old in snaps.into_iter().skip(3) {
                    let p = ws.join(".studio").join("snapshots").join(&old.id);
                    if p.exists() && std::fs::remove_dir_all(&p).is_ok() {
                        *removed += 1;
                    }
                }
            }
        }
    };

    match scope {
        "temp_junk" => {
            purge_temp_junk(&mut removed_items);
        }
        "jar_cache" => {
            removed_items += clear_jar_cache()?;
        }
        "server_runners" => {
            if runners_dir.is_dir() {
                if let Ok(entries) = std::fs::read_dir(&runners_dir) {
                    for entry in entries.flatten() {
                        if std::fs::remove_dir_all(entry.path()).is_ok() {
                            removed_items += 1;
                        }
                    }
                }
            }
        }
        "java_runtimes" => {
            if runtimes_dir.is_dir() {
                if let Ok(entries) = std::fs::read_dir(&runtimes_dir) {
                    for entry in entries.flatten() {
                        if std::fs::remove_dir_all(entry.path()).is_ok() {
                            removed_items += 1;
                        }
                    }
                }
            }
        }
        "old_snapshots" => {
            purge_old_snapshots(&mut removed_items);
        }
        _ => {
            // "all_leftovers": temp junk + jar cache + server runners + old snapshots (keeps installed Java runtimes)
            purge_temp_junk(&mut removed_items);
            removed_items += clear_jar_cache()?;
            if runners_dir.is_dir() {
                if let Ok(entries) = std::fs::read_dir(&runners_dir) {
                    for entry in entries.flatten() {
                        if std::fs::remove_dir_all(entry.path()).is_ok() {
                            removed_items += 1;
                        }
                    }
                }
            }
            purge_old_snapshots(&mut removed_items);
        }
    }

    let after = get_storage_breakdown(workspace_dir);
    let freed_bytes = before.total_bytes.saturating_sub(after.total_bytes);

    Ok(PurgeResult {
        scope: scope.to_string(),
        freed_bytes,
        removed_items,
        breakdown: after,
    })
}
