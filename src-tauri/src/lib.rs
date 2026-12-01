use modpack_core::adopt::{adopt_workspace, AdoptOutcome};
use modpack_core::balance::{
    run_auto_headless_gear_dump, run_headless_gear_dump, scan_balance_audit,
    write_damage_type_unification, write_gear_balance_patch, write_kubejs_gear_dumper,
    BalanceAuditReport, HeadlessDumpResult,
};
use modpack_core::bisect::{
    bisect_mods, run_auto_bisect, run_auto_bisect_with_oracle, BisectOracle, BisectResult,
};
use modpack_core::cache_db::{CacheIndex, CacheStats};
use modpack_core::config_editor::{
    list_config_files, parse_config_file, save_config_entries, ConfigEntry, ConfigFileInfo,
    ParsedConfig,
};
use modpack_core::curseforge::unified_search;
use modpack_core::diagnostics::{diagnose_workspace, DiagnosticItem};
use modpack_core::diagnostics_suite::{run_diagnostic_suites, SuiteRunReport};
use modpack_core::export::{
    export_curseforge_zip, export_mrpack, export_server_pack, generate_changelog_markdown,
    generate_modlist_markdown, ExportOutcome,
};
use modpack_core::forensics::{
    analyze_log_text_tier1, analyze_log_tier1, Tier1ForensicsReport,
};
use modpack_core::git::{
    git_checkout_branch, git_commit_all, git_commit_staged, git_discard_file, git_file_diff,
    git_init_modpack, git_pull, git_push, git_stage_all, git_stage_file, git_stash_pop,
    git_stash_push, git_status, git_unstage_all, git_unstage_file, GitFileDiff, GitStatusInfo,
};
use modpack_core::import::{import_modpack_archive, ImportOutcome};
use modpack_core::instance_tools::{
    backup_world_zip, clone_instance, export_multimc_zip, list_instance_assets,
    list_instance_worlds, load_instance_settings, save_instance_settings, toggle_instance_asset,
    CloneInstanceOptions, CloneInstanceOutcome, InstanceAssetInfo, InstanceLaunchSettings,
    WorldSaveInfo,
};
use modpack_core::java::{
    detect_java_installations, download_java_runtime_with_progress, run_auto_smoke_test,
    run_server_smoke_test, JavaInstallation, SmokeTestResult,
};
use modpack_core::logs::{list_log_files, read_log_file, LogFileInfo, ParsedLog};
use modpack_core::manifest::{init_pack, PackLock, PackManifest};
use modpack_core::migrate::{
    check_migration, execute_migration, MigrationExecutionResult, MigrationOptions,
    MigrationReport,
};
use modpack_core::model::{ModLoader, Project, ProjectVersion, Side};
use modpack_core::modrinth::ModrinthClient;
use modpack_core::search::{search_workspace_text, TextMatch};
use modpack_core::settings::{
    clear_jar_cache, get_storage_breakdown, purge_storage, AppSettings, PurgeResult,
    StorageBreakdown,
};
use modpack_core::snapshot::{
    create_snapshot, diff_snapshot, diff_snapshot_files, list_snapshots, rollback_snapshot,
    FileDiffEntry, SnapshotDiff, SnapshotInfo,
};
use modpack_core::studio_editors::{scan_studio_assets, StudioAssetsSummary};
use modpack_core::sync::{
    add_curseforge_mod, add_modrinth_mod, install_modrinth_asset, prune_orphan_mods, remove_mod,
    set_mod_meta, set_mod_pin, set_mod_side, sync_mods_dir, toggle_mod, update_all_mods,
    AddModOutcome, ModUpdateItem,
};
use modpack_core::workspace::{
    create_workspace_dir, delete_workspace_path, detect_launcher_instances, list_workspace_tree,
    read_workspace_file, scan_launchers, write_workspace_file, DetectedInstance,
    LauncherScanResult, WorkspaceNode,
};
use modpack_core::AppInfo;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter};
use tauri_plugin_shell::ShellExt;

#[derive(Debug, Clone, Serialize)]
pub struct RuntimeProgressEvent {
    pub percent: u8,
    pub message: String,
    pub active: bool,
}

#[derive(Debug, Serialize)]
pub struct BootstrapReport {
    pub cache: Option<CacheStats>,
    pub launchers: LauncherScanResult,
    pub java_runtimes: Vec<JavaInstallation>,
}

fn emit_runtime_progress(app: &AppHandle, percent: u8, message: impl Into<String>, active: bool) {
    let _ = app.emit(
        "runtime:download-progress",
        RuntimeProgressEvent {
            percent,
            message: message.into(),
            active,
        },
    );
}

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Serialize)]
pub struct WorkspaceSnapshot {
    pub path: String,
    pub manifest: Option<PackManifest>,
    pub lock: Option<PackLock>,
    pub tree: Vec<WorkspaceNode>,
    pub snapshots: Vec<SnapshotInfo>,
    pub diagnostics: Vec<DiagnosticItem>,
}

#[tauri::command]
fn get_app_info() -> AppInfo {
    modpack_core::app_info()
}

#[tauri::command]
fn list_detected_instances() -> Vec<DetectedInstance> {
    detect_launcher_instances()
}

#[tauri::command]
async fn scan_launcher_locations() -> Result<LauncherScanResult, String> {
    tauri::async_runtime::spawn_blocking(scan_launchers)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn reveal_in_explorer(path: String) -> Result<(), String> {
    let target = PathBuf::from(&path);
    if !target.exists() {
        return Err(format!("Path does not exist: {path}"));
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
async fn sync_workspace_cmd(path: String) -> Result<usize, String> {
    let dir = PathBuf::from(&path);
    let manifest = PackManifest::load(&dir).map_err(|e| e.to_string())?;
    let lock = PackLock::load_or_empty(&dir, &manifest.mc_version, manifest.loader)
        .map_err(|e| e.to_string())?;
    sync_mods_dir(&dir, &lock).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn open_workspace(path: String) -> Result<WorkspaceSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = PathBuf::from(&path);
        let tree = list_workspace_tree(&dir, 3).map_err(|e| e.to_string())?;
        let manifest = PackManifest::load(&dir).ok();
        let lock = manifest
            .as_ref()
            .and_then(|m| PackLock::load_or_empty(&dir, &m.mc_version, m.loader).ok());
        let snapshots = list_snapshots(&dir).unwrap_or_default();
        let diagnostics = diagnose_workspace(&dir);

        Ok(WorkspaceSnapshot {
            path,
            manifest,
            lock,
            tree,
            snapshots,
            diagnostics,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn init_workspace(
    path: String,
    name: String,
    mc_version: String,
    loader: ModLoader,
) -> Result<PackManifest, String> {
    init_pack(&PathBuf::from(path), name, mc_version, loader).map_err(|e| e.to_string())
}

#[tauri::command]
async fn adopt_workspace_cmd(
    path: String,
    name: String,
    mc_version: String,
    loader: ModLoader,
) -> Result<AdoptOutcome, String> {
    adopt_workspace(&PathBuf::from(path), &name, &mc_version, loader)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn search_mods(
    query: String,
    mc_version: Option<String>,
    loader: Option<ModLoader>,
) -> Result<Vec<Project>, String> {
    unified_search(&query, mc_version.as_deref(), loader, 20)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn add_mod_to_workspace(
    app: AppHandle,
    path: String,
    mod_id: String,
    side: Side,
) -> Result<AddModOutcome, String> {
    let dir = PathBuf::from(&path);
    let _ = create_snapshot(&dir, &format!("pre_add_{mod_id}"));
    // Primary: Modrinth. Cross-platform fallback: CurseForge -> mods/ if unavailable on Modrinth.
    match add_modrinth_mod(&dir, &mod_id, side, None).await {
        Ok(outcome) => Ok(outcome),
        Err(mr_err) => {
            add_curseforge_mod_cmd(app, path, mod_id, side)
                .await
                .map_err(|cf_err| {
                    format!("Not available on Modrinth ({mr_err}); CurseForge fallback: {cf_err}")
                })
        }
    }
}

#[tauri::command]
fn remove_mod_from_workspace(path: String, mod_id: String) -> Result<bool, String> {
    let dir = PathBuf::from(&path);
    let _ = create_snapshot(&dir, &format!("pre_remove_{mod_id}"));
    remove_mod(&dir, &mod_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn toggle_mod_in_workspace(path: String, mod_id: String, enabled: bool) -> Result<bool, String> {
    toggle_mod(&PathBuf::from(path), &mod_id, enabled).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_mod_pin_cmd(path: String, mod_id: String, pin: Option<String>) -> Result<bool, String> {
    set_mod_pin(&PathBuf::from(path), &mod_id, pin).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_mod_side_cmd(path: String, mod_id: String, side: Side) -> Result<bool, String> {
    set_mod_side(&PathBuf::from(path), &mod_id, side).map_err(|e| e.to_string())
}

#[tauri::command]
fn diff_snapshot_cmd(path: String, snapshot_id: String) -> Result<SnapshotDiff, String> {
    diff_snapshot(&PathBuf::from(path), &snapshot_id).map_err(|e| e.to_string())
}

#[tauri::command]
async fn update_mods_cmd(path: String, dry_run: bool) -> Result<Vec<ModUpdateItem>, String> {
    update_all_mods(&PathBuf::from(path), dry_run)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn export_mrpack_cmd(
    path: String,
    output_path: String,
    side: Side,
) -> Result<ExportOutcome, String> {
    export_mrpack(&PathBuf::from(path), &PathBuf::from(output_path), side)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn load_instance_settings_cmd(path: String) -> InstanceLaunchSettings {
    load_instance_settings(&PathBuf::from(path))
}

#[tauri::command]
fn save_instance_settings_cmd(
    path: String,
    settings: InstanceLaunchSettings,
) -> Result<(), String> {
    save_instance_settings(&PathBuf::from(path), &settings).map_err(|e| e.to_string())
}

#[tauri::command]
async fn clone_instance_cmd(
    source_path: String,
    target_path: String,
    new_name: String,
    options: CloneInstanceOptions,
) -> Result<CloneInstanceOutcome, String> {
    tauri::async_runtime::spawn_blocking(move || {
        clone_instance(
            &PathBuf::from(source_path),
            &PathBuf::from(target_path),
            &new_name,
            &options,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn export_multimc_zip_cmd(
    path: String,
    output_path: String,
    include_saves: bool,
) -> Result<ExportOutcome, String> {
    export_multimc_zip(&PathBuf::from(path), &PathBuf::from(output_path), include_saves)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_instance_worlds_cmd(path: String) -> Result<Vec<WorldSaveInfo>, String> {
    list_instance_worlds(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
async fn backup_world_zip_cmd(
    path: String,
    world_name: String,
    output_path: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        backup_world_zip(
            &PathBuf::from(path),
            &world_name,
            &PathBuf::from(output_path),
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn list_instance_assets_cmd(
    path: String,
    folder: String,
) -> Result<Vec<InstanceAssetInfo>, String> {
    list_instance_assets(&PathBuf::from(path), &folder).map_err(|e| e.to_string())
}

#[tauri::command]
fn toggle_instance_asset_cmd(
    path: String,
    folder: String,
    filename: String,
    enabled: bool,
) -> Result<bool, String> {
    toggle_instance_asset(&PathBuf::from(path), &folder, &filename, enabled)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn export_curseforge_zip_cmd(
    path: String,
    output_path: String,
    side: Side,
) -> Result<ExportOutcome, String> {
    export_curseforge_zip(&PathBuf::from(path), &PathBuf::from(output_path), side)
        .map_err(|e| e.to_string())
}

/// Open a CurseForge mod directly in the CurseForge Desktop App (via `curseforge://` URI)
/// or fall back to its CurseForge web page when only a slug is available.
fn open_in_curseforge_app(project_id_or_slug: &str, file_id: Option<&str>) -> Result<String, String> {
    let trimmed = project_id_or_slug.trim();
    let uri = if trimmed.chars().all(|c| c.is_ascii_digit()) && !trimmed.is_empty() {
        match file_id.filter(|f| !f.trim().is_empty()) {
            Some(fid) => format!("curseforge://install?addonId={trimmed}&fileId={fid}"),
            None => format!("curseforge://install?addonId={trimmed}"),
        }
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://www.curseforge.com/minecraft/mc-mods/{trimmed}")
    };

    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/C", "start", "", &uri]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn()
            .map_err(|e| format!("Failed to launch CurseForge ({uri}): {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&uri)
            .spawn()
            .map_err(|e| format!("Failed to launch CurseForge ({uri}): {e}"))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&uri)
            .spawn()
            .map_err(|e| format!("Failed to launch CurseForge ({uri}): {e}"))?;
    }

    Ok(uri)
}

#[tauri::command]
fn open_curseforge_mod_cmd(
    project_id_or_slug: String,
    file_id: Option<String>,
) -> Result<String, String> {
    open_in_curseforge_app(&project_id_or_slug, file_id.as_deref())
}

#[tauri::command]
async fn add_curseforge_mod_cmd(
    app: AppHandle,
    path: String,
    mod_id: String,
    side: Side,
) -> Result<AddModOutcome, String> {
    let dir = PathBuf::from(&path);
    let _ = create_snapshot(&dir, &format!("pre_add_cf_{mod_id}"));

    let has_api_key = std::env::var("CURSEFORGE_API_KEY")
        .ok()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
        || !AppSettings::load().curseforge_api_key.trim().is_empty();

    if has_api_key {
        match add_curseforge_mod(&dir, &mod_id, side).await {
            Ok(outcome) => return Ok(outcome),
            Err(e) => {
                let msg = e.to_string();
                if msg.contains("disallows third-party downloads") {
                    let _ = open_in_curseforge_app(&mod_id, None);
                    return Err(format!(
                        "{msg} — Opened CurseForge automatically for `{mod_id}`."
                    ));
                }
                return Err(msg);
            }
        }
    }

    // No CurseForge API key configured: use bundled `packwiz` sidecar automatically
    let prev_lock = PackManifest::load(&dir)
        .ok()
        .and_then(|m| PackLock::load_or_empty(&dir, &m.mc_version, m.loader).ok());
    let prev_slugs: std::collections::HashSet<String> = prev_lock
        .map(|l| l.locked_mods.into_iter().map(|m| m.slug).collect())
        .unwrap_or_default();

    let sidecar = app
        .shell()
        .sidecar("packwiz")
        .map_err(|e| format!("Bundled packwiz sidecar unavailable: {e}"))?;
    let output = sidecar
        .current_dir(&dir)
        .args(["curseforge", "add", "-y", &mod_id])
        .output()
        .await
        .map_err(|e| format!("Failed running packwiz curseforge add: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let combined_lower = format!("{stdout}\n{stderr}").to_ascii_lowercase();

    if !output.status.success() {
        if combined_lower.contains("third-party")
            || combined_lower.contains("manual")
            || combined_lower.contains("cannot be downloaded")
            || combined_lower.contains("distribution")
        {
            let _ = open_in_curseforge_app(&mod_id, None);
            return Err(format!(
                "Third-party download unavailable on CurseForge — opened CurseForge automatically for `{mod_id}`."
            ));
        }
        return Err(if stderr.trim().is_empty() {
            stdout.trim().to_string()
        } else {
            stderr.trim().to_string()
        });
    }

    // Reload packwiz index & check newly added mods
    let manifest = PackManifest::load(&dir).map_err(|e| e.to_string())?;
    let lock =
        PackLock::load_or_empty(&dir, &manifest.mc_version, manifest.loader).map_err(|e| e.to_string())?;

    let added: Vec<_> = lock
        .locked_mods
        .iter()
        .filter(|m| !prev_slugs.contains(&m.slug))
        .cloned()
        .collect();

    // Check if any newly added CurseForge mod has no direct download URL (third-party download blocked)
    for m in &added {
        if m.url.trim().is_empty() {
            let target = if m.project_id.chars().all(|c| c.is_ascii_digit()) {
                m.project_id.as_str()
            } else {
                m.slug.as_str()
            };
            let fid = if m.version_id.chars().all(|c| c.is_ascii_digit()) {
                Some(m.version_id.as_str())
            } else {
                None
            };
            let _ = open_in_curseforge_app(target, fid);
        }
    }

    if side != Side::Both {
        for m in &added {
            let _ = set_mod_side(&dir, &m.slug, side);
        }
    }

    let downloadable_lock = PackLock {
        mc_version: lock.mc_version.clone(),
        loader: lock.loader,
        locked_mods: lock
            .locked_mods
            .into_iter()
            .filter(|m| !m.url.trim().is_empty())
            .collect(),
    };
    let _ = sync_mods_dir(&dir, &downloadable_lock).await;

    Ok(AddModOutcome {
        added,
        skipped_existing: Vec::new(),
    })
}

#[tauri::command]
async fn detect_java_cmd() -> Result<Vec<JavaInstallation>, String> {
    tauri::async_runtime::spawn_blocking(detect_java_installations)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn bootstrap_environment() -> Result<BootstrapReport, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let cache = CacheIndex::open_default().and_then(|idx| idx.stats().ok());
        let launchers = scan_launchers();
        let java_runtimes = detect_java_installations();
        BootstrapReport {
            cache,
            launchers,
            java_runtimes,
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_packwiz_sidecar_cmd(
    app: AppHandle,
    workspace_path: String,
    args: Vec<String>,
) -> Result<String, String> {
    let sidecar = app
        .shell()
        .sidecar("packwiz")
        .map_err(|e| format!("Failed to locate bundled packwiz sidecar: {e}"))?;
    let output = sidecar
        .current_dir(&workspace_path)
        .args(&args)
        .output()
        .await
        .map_err(|e| format!("Failed to execute packwiz sidecar: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        return Err(if stderr.is_empty() { stdout } else { stderr });
    }
    Ok(stdout)
}

#[tauri::command]
async fn download_java_runtime_cmd(
    app: AppHandle,
    major_version: u32,
) -> Result<JavaInstallation, String> {
    emit_runtime_progress(
        &app,
        5,
        format!("Provisioning Temurin JRE {major_version}..."),
        true,
    );
    let app_cb = app.clone();
    let res = download_java_runtime_with_progress(major_version, move |pct, msg| {
        emit_runtime_progress(&app_cb, pct, msg, pct < 100);
    })
    .await;
    emit_runtime_progress(&app, 100, "", false);
    res.map_err(|e| e.to_string())
}

#[tauri::command]
fn prune_orphans_cmd(path: String) -> Result<Vec<String>, String> {
    prune_orphan_mods(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn export_server_pack_cmd(path: String, output_dir: String) -> Result<ExportOutcome, String> {
    export_server_pack(&PathBuf::from(path), &PathBuf::from(output_dir))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn diff_snapshot_files_cmd(path: String, snapshot_id: String) -> Result<Vec<FileDiffEntry>, String> {
    diff_snapshot_files(&PathBuf::from(path), &snapshot_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn cache_stats_cmd() -> Option<CacheStats> {
    CacheIndex::open_default().and_then(|idx| idx.stats().ok())
}

#[tauri::command]
fn get_settings_cmd() -> AppSettings {
    AppSettings::load()
}

#[tauri::command]
fn save_settings_cmd(settings: AppSettings) -> Result<(), String> {
    settings.save().map_err(|e| e.to_string())
}

#[tauri::command]
fn clear_jar_cache_cmd() -> Result<usize, String> {
    clear_jar_cache().map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_storage_breakdown_cmd(
    workspace_path: Option<String>,
) -> Result<StorageBreakdown, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let ws = workspace_path.map(PathBuf::from);
        get_storage_breakdown(ws.as_deref())
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn purge_storage_cmd(
    scope: String,
    workspace_path: Option<String>,
) -> Result<PurgeResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let ws = workspace_path.map(PathBuf::from);
        purge_storage(&scope, ws.as_deref()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn search_workspace_text_cmd(path: String, query: String) -> Result<Vec<TextMatch>, String> {
    search_workspace_text(&PathBuf::from(path), &query, 200).map_err(|e| e.to_string())
}

#[tauri::command]
async fn search_content_cmd(
    query: String,
    project_type: String,
    mc_version: Option<String>,
    loader: Option<ModLoader>,
) -> Result<Vec<Project>, String> {
    if project_type == "mod" {
        unified_search(&query, mc_version.as_deref(), loader, 20)
            .await
            .map_err(|e| e.to_string())
    } else {
        ModrinthClient::new()
            .search_by_type(&query, &project_type, mc_version.as_deref(), loader, 20)
            .await
            .map_err(|e| e.to_string())
    }
}

#[tauri::command]
async fn install_asset_cmd(
    path: String,
    mod_id: String,
    project_type: String,
    mc_version: Option<String>,
) -> Result<String, String> {
    install_modrinth_asset(
        &PathBuf::from(path),
        &mod_id,
        &project_type,
        mc_version.as_deref(),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_mod_versions_cmd(
    mod_id: String,
    mc_version: Option<String>,
    loader: Option<ModLoader>,
) -> Result<Vec<ProjectVersion>, String> {
    ModrinthClient::new()
        .get_versions(&mod_id, mc_version.as_deref(), loader)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn add_mod_pinned_cmd(
    path: String,
    mod_id: String,
    side: Side,
    version_pin: Option<String>,
) -> Result<AddModOutcome, String> {
    let dir = PathBuf::from(&path);
    let _ = create_snapshot(&dir, &format!("pre_add_{mod_id}"));
    add_modrinth_mod(&dir, &mod_id, side, version_pin.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn import_modpack_cmd(
    archive_path: String,
    target_dir: String,
) -> Result<ImportOutcome, String> {
    import_modpack_archive(&PathBuf::from(archive_path), &PathBuf::from(target_dir))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn check_migration_cmd(
    path: String,
    target_mc: String,
    target_loader: ModLoader,
) -> Result<MigrationReport, String> {
    check_migration(&PathBuf::from(path), &target_mc, target_loader)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn execute_migration_cmd(
    source_path: String,
    target_path: String,
    new_pack_name: Option<String>,
    target_mc: String,
    target_loader: ModLoader,
    options: MigrationOptions,
) -> Result<MigrationExecutionResult, String> {
    execute_migration(
        &PathBuf::from(source_path),
        &PathBuf::from(target_path),
        new_pack_name,
        &target_mc,
        target_loader,
        options,
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn update_pack_manifest_cmd(
    path: String,
    name: String,
    version: String,
    author: String,
    description: String,
    mc_version: String,
    loader: ModLoader,
    loader_version: Option<String>,
) -> Result<PackManifest, String> {
    let dir = PathBuf::from(&path);
    let mut manifest = PackManifest::load(&dir).map_err(|e| e.to_string())?;
    manifest.name = name.trim().to_string();
    manifest.version = version.trim().to_string();
    manifest.author = author.trim().to_string();
    manifest.description = description.trim().to_string();
    manifest.mc_version = mc_version.trim().to_string();
    manifest.loader = loader;
    manifest.loader_version = loader_version
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    manifest.save(&dir).map_err(|e| e.to_string())?;
    Ok(manifest)
}

#[tauri::command]
fn generate_modlist_cmd(path: String) -> Result<String, String> {
    generate_modlist_markdown(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn generate_changelog_cmd(path: String, snapshot_id: String) -> Result<String, String> {
    generate_changelog_markdown(&PathBuf::from(path), &snapshot_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_mod_meta_cmd(
    path: String,
    mod_id: String,
    tags: Vec<String>,
    note: String,
) -> Result<bool, String> {
    set_mod_meta(&PathBuf::from(path), &mod_id, tags, note).map_err(|e| e.to_string())
}

#[tauri::command]
async fn git_status_cmd(path: String) -> Result<GitStatusInfo, String> {
    tauri::async_runtime::spawn_blocking(move || git_status(&PathBuf::from(path)))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn git_init_cmd(path: String) -> Result<GitStatusInfo, String> {
    git_init_modpack(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_commit_cmd(path: String, message: String) -> Result<String, String> {
    git_commit_all(&PathBuf::from(path), &message).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_stage_file_cmd(path: String, rel_path: String) -> Result<GitStatusInfo, String> {
    git_stage_file(&PathBuf::from(path), &rel_path).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_stage_all_cmd(path: String) -> Result<GitStatusInfo, String> {
    git_stage_all(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_unstage_file_cmd(path: String, rel_path: String) -> Result<GitStatusInfo, String> {
    git_unstage_file(&PathBuf::from(path), &rel_path).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_unstage_all_cmd(path: String) -> Result<GitStatusInfo, String> {
    git_unstage_all(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_discard_file_cmd(path: String, rel_path: String) -> Result<GitStatusInfo, String> {
    git_discard_file(&PathBuf::from(path), &rel_path).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_file_diff_cmd(path: String, rel_path: String, staged: bool) -> Result<GitFileDiff, String> {
    git_file_diff(&PathBuf::from(path), &rel_path, staged).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_commit_staged_cmd(path: String, message: String, amend: bool) -> Result<String, String> {
    git_commit_staged(&PathBuf::from(path), &message, amend).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_checkout_branch_cmd(
    path: String,
    branch_name: String,
    create_new: bool,
) -> Result<GitStatusInfo, String> {
    git_checkout_branch(&PathBuf::from(path), &branch_name, create_new).map_err(|e| e.to_string())
}

#[tauri::command]
async fn git_pull_cmd(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        git_pull(&PathBuf::from(path)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn git_push_cmd(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        git_push(&PathBuf::from(path)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn git_stash_push_cmd(path: String, message: Option<String>) -> Result<String, String> {
    git_stash_push(&PathBuf::from(path), message.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
fn git_stash_pop_cmd(path: String) -> Result<String, String> {
    git_stash_pop(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
async fn scan_studio_assets_cmd(path: String) -> Result<StudioAssetsSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        scan_studio_assets(&PathBuf::from(path)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn run_auto_smoke_test_cmd(
    app: AppHandle,
    path: String,
    java_bin: Option<String>,
    timeout_secs: Option<u64>,
) -> Result<SmokeTestResult, String> {
    emit_runtime_progress(&app, 15, "Provisioning JRE & headless server for smoke test...", true);
    let res = run_auto_smoke_test(
        &PathBuf::from(path),
        java_bin.as_deref(),
        timeout_secs.unwrap_or(180),
    )
    .await;
    emit_runtime_progress(&app, 100, "", false);
    res.map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_auto_bisect_cmd(
    app: AppHandle,
    path: String,
    java_bin: Option<String>,
    timeout_secs: Option<u64>,
) -> Result<BisectResult, String> {
    emit_runtime_progress(&app, 15, "Provisioning JRE & headless runner for auto-bisect...", true);
    let res = run_auto_bisect(
        &PathBuf::from(path),
        java_bin.as_deref(),
        timeout_secs.unwrap_or(180),
    )
    .await;
    emit_runtime_progress(&app, 100, "", false);
    res.map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_smoke_test_cmd(
    path: String,
    server_jar: String,
    java_bin: Option<String>,
    timeout_secs: Option<u64>,
) -> Result<SmokeTestResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run_server_smoke_test(
            &PathBuf::from(path),
            &PathBuf::from(server_jar),
            java_bin.as_deref(),
            timeout_secs.unwrap_or(120),
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn run_bisect_cmd(
    path: String,
    server_jar: String,
    java_bin: Option<String>,
    timeout_secs: Option<u64>,
) -> Result<BisectResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        bisect_mods(
            &PathBuf::from(path),
            &PathBuf::from(server_jar),
            java_bin.as_deref(),
            timeout_secs.unwrap_or(120),
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn create_snapshot_cmd(path: String, label: String) -> Result<SnapshotInfo, String> {
    create_snapshot(&PathBuf::from(path), &label).map_err(|e| e.to_string())
}

#[tauri::command]
async fn rollback_snapshot_cmd(path: String, snapshot_id: String) -> Result<SnapshotInfo, String> {
    rollback_snapshot(&PathBuf::from(path), &snapshot_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn read_workspace_file_cmd(path: String, relative_path: String) -> Result<String, String> {
    read_workspace_file(&PathBuf::from(path), &relative_path).map_err(|e| e.to_string())
}

#[tauri::command]
fn write_workspace_file_cmd(
    path: String,
    relative_path: String,
    content: String,
) -> Result<(), String> {
    write_workspace_file(&PathBuf::from(path), &relative_path, &content)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn create_workspace_dir_cmd(path: String, relative_path: String) -> Result<(), String> {
    create_workspace_dir(&PathBuf::from(path), &relative_path).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_workspace_path_cmd(path: String, relative_path: String) -> Result<(), String> {
    delete_workspace_path(&PathBuf::from(path), &relative_path).map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct ExternalEditor {
    pub id: String,
    pub label: String,
}

#[tauri::command]
fn list_config_files_cmd(path: String) -> Result<Vec<ConfigFileInfo>, String> {
    list_config_files(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn parse_config_file_cmd(path: String, relative_path: String) -> Result<ParsedConfig, String> {
    parse_config_file(&PathBuf::from(path), &relative_path).map_err(|e| e.to_string())
}

#[tauri::command]
fn save_config_entries_cmd(
    path: String,
    relative_path: String,
    entries: Vec<ConfigEntry>,
) -> Result<(), String> {
    save_config_entries(&PathBuf::from(path), &relative_path, &entries).map_err(|e| e.to_string())
}

fn find_editor_binary(editor_id: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let local = std::env::var("LOCALAPPDATA").ok().map(PathBuf::from);
        let pf = std::env::var("ProgramFiles").ok().map(PathBuf::from);
        let pf86 = std::env::var("ProgramFiles(x86)").ok().map(PathBuf::from);

        match editor_id {
            "notepad" => Some(PathBuf::from("notepad.exe")),
            "vscode" => {
                if let Some(l) = &local {
                    let p = l.join("Programs").join("Microsoft VS Code").join("Code.exe");
                    if p.is_file() {
                        return Some(p);
                    }
                }
                if let Some(p) = &pf {
                    let c = p.join("Microsoft VS Code").join("Code.exe");
                    if c.is_file() {
                        return Some(c);
                    }
                }
                None
            }
            "notepadpp" => {
                for base in [pf, pf86].into_iter().flatten() {
                    let c = base.join("Notepad++").join("notepad++.exe");
                    if c.is_file() {
                        return Some(c);
                    }
                }
                None
            }
            "cursor" => local
                .map(|l| l.join("Programs").join("cursor").join("Cursor.exe"))
                .filter(|p| p.is_file()),
            "sublime" => pf
                .map(|p| p.join("Sublime Text").join("sublime_text.exe"))
                .filter(|p| p.is_file()),
            _ => None,
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = editor_id;
        None
    }
}

#[tauri::command]
fn list_external_editors() -> Vec<ExternalEditor> {
    let mut editors = vec![ExternalEditor {
        id: "default".to_string(),
        label: "Default App".to_string(),
    }];

    for (id, label) in [
        ("notepad", "Notepad"),
        ("notepadpp", "Notepad++"),
        ("vscode", "VS Code"),
        ("cursor", "Cursor"),
        ("sublime", "Sublime Text"),
    ] {
        if find_editor_binary(id).is_some() {
            editors.push(ExternalEditor {
                id: id.to_string(),
                label: label.to_string(),
            });
        }
    }

    editors
}

#[tauri::command]
fn open_file_in_app(
    path: String,
    relative_path: String,
    editor_id: String,
) -> Result<(), String> {
    let rel = std::path::Path::new(&relative_path);
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!("Invalid relative path: {relative_path}"));
    }
    let full_path = PathBuf::from(&path).join(rel);
    if !full_path.exists() {
        return Err(format!("File does not exist: {}", full_path.display()));
    }

    if editor_id == "default" {
        #[cfg(target_os = "windows")]
        {
            std::process::Command::new("cmd")
                .args(["/C", "start", "", &full_path.to_string_lossy()])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .arg(&full_path)
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            std::process::Command::new("xdg-open")
                .arg(&full_path)
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        return Ok(());
    }

    let bin = find_editor_binary(&editor_id)
        .ok_or_else(|| format!("Editor `{editor_id}` is not installed"))?;
    std::process::Command::new(bin)
        .arg(&full_path)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

#[tauri::command]
fn list_log_files_cmd(path: String) -> Result<Vec<LogFileInfo>, String> {
    list_log_files(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn read_log_file_cmd(
    path: String,
    relative_path: String,
    max_lines: Option<usize>,
) -> Result<ParsedLog, String> {
    read_log_file(&PathBuf::from(path), &relative_path, max_lines.unwrap_or(1500))
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_workspace_command(path: String, command: String) -> Result<CommandOutput, String> {
    let trimmed = command.trim().to_string();
    if trimmed.is_empty() {
        return Err("Command is empty".to_string());
    }
    let dir = PathBuf::from(&path);
    if !dir.is_dir() {
        return Err(format!("Workspace directory does not exist: {path}"));
    }

    // If command starts with `modpack`, prepend sibling `modpack.exe` path if present
    let effective_cmd = resolve_modpack_cli_command(&trimmed);

    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "windows")]
        let output = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &effective_cmd])
            .current_dir(&dir)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;

        #[cfg(not(target_os = "windows"))]
        let output = std::process::Command::new("sh")
            .args(["-c", &effective_cmd])
            .current_dir(&dir)
            .output()
            .map_err(|e| e.to_string())?;

        Ok(CommandOutput {
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            exit_code: output.status.code().unwrap_or(-1),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

fn resolve_modpack_cli_command(cmd: &str) -> String {
    let is_modpack = cmd == "modpack" || cmd.starts_with("modpack ");
    if !is_modpack {
        return cmd.to_string();
    }
    let bin_name = if cfg!(target_os = "windows") {
        "modpack.exe"
    } else {
        "modpack"
    };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(sibling) = exe.parent().map(|d| d.join(bin_name)) {
            if sibling.is_file() {
                let rest = cmd.strip_prefix("modpack").unwrap_or("");
                return format!("& \"{}\" {}", sibling.display(), rest.trim());
            }
        }
    }
    cmd.to_string()
}

#[tauri::command]
async fn scan_balance_audit_cmd(path: String) -> Result<BalanceAuditReport, String> {
    tauri::async_runtime::spawn_blocking(move || scan_balance_audit(&PathBuf::from(&path)))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_auto_headless_gear_dump_cmd(
    app: AppHandle,
    path: String,
    java_bin: Option<String>,
    timeout_secs: Option<u64>,
) -> Result<HeadlessDumpResult, String> {
    emit_runtime_progress(&app, 15, "Provisioning JRE, server & KubeJS for headless audit...", true);
    let res = run_auto_headless_gear_dump(
        &PathBuf::from(path),
        java_bin.as_deref(),
        timeout_secs.unwrap_or(240),
    )
    .await;
    emit_runtime_progress(&app, 100, "", false);
    res.map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_headless_gear_dump_cmd(
    path: String,
    server_jar: String,
    java_bin: Option<String>,
    timeout_secs: Option<u64>,
) -> Result<HeadlessDumpResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run_headless_gear_dump(
            &PathBuf::from(path),
            &PathBuf::from(server_jar),
            java_bin.as_deref(),
            timeout_secs.unwrap_or(180),
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn write_kubejs_gear_dumper_cmd(path: String) -> Result<String, String> {
    write_kubejs_gear_dumper(&PathBuf::from(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn write_damage_type_unification_cmd(
    path: String,
    family: String,
    damage_type_ids: Vec<String>,
    include_kubejs_hook: bool,
) -> Result<Vec<String>, String> {
    write_damage_type_unification(
        &PathBuf::from(&path),
        &family,
        &damage_type_ids,
        include_kubejs_hook,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_diagnostic_suites_cmd(
    path: String,
    suites: Vec<String>,
    mspt_threshold: Option<f64>,
) -> Result<SuiteRunReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run_diagnostic_suites(&PathBuf::from(path), &suites, mspt_threshold.unwrap_or(50.0))
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn forensics_parse_log_cmd(
    path: String,
    log_path: Option<String>,
) -> Result<Tier1ForensicsReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        analyze_log_tier1(&PathBuf::from(path), log_path.as_deref()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn forensics_parse_text_cmd(
    path: String,
    display_name: String,
    raw_text: String,
) -> Result<Tier1ForensicsReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        analyze_log_text_tier1(&PathBuf::from(path), &display_name, &raw_text)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_auto_bisect_oracle_cmd(
    app: AppHandle,
    path: String,
    oracle: BisectOracle,
    java_bin: Option<String>,
    timeout_secs: Option<u64>,
) -> Result<BisectResult, String> {
    emit_runtime_progress(
        &app,
        15,
        "Provisioning JRE & headless runner for symptom bisect...",
        true,
    );
    let res = run_auto_bisect_with_oracle(
        &PathBuf::from(path),
        java_bin.as_deref(),
        timeout_secs.unwrap_or(180),
        oracle,
    )
    .await;
    emit_runtime_progress(&app, 100, "", false);
    res.map_err(|e| e.to_string())
}

#[tauri::command]
fn write_gear_balance_patch_cmd(
    path: String,
    item_id: String,
    attack_damage: Option<f64>,
    attack_speed: Option<f64>,
    armor: Option<f64>,
    toughness: Option<f64>,
    durability: Option<u32>,
) -> Result<String, String> {
    write_gear_balance_patch(
        &PathBuf::from(&path),
        &item_id,
        attack_damage,
        attack_speed,
        armor,
        toughness,
        durability,
    )
    .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            bootstrap_environment,
            run_packwiz_sidecar_cmd,
            list_detected_instances,
            scan_launcher_locations,
            reveal_in_explorer,
            sync_workspace_cmd,
            open_workspace,
            init_workspace,
            adopt_workspace_cmd,
            search_mods,
            add_mod_to_workspace,
            remove_mod_from_workspace,
            toggle_mod_in_workspace,
            set_mod_pin_cmd,
            set_mod_side_cmd,
            diff_snapshot_cmd,
            update_mods_cmd,
            export_mrpack_cmd,
            export_curseforge_zip_cmd,
            export_multimc_zip_cmd,
            load_instance_settings_cmd,
            save_instance_settings_cmd,
            clone_instance_cmd,
            list_instance_worlds_cmd,
            backup_world_zip_cmd,
            list_instance_assets_cmd,
            toggle_instance_asset_cmd,
            add_curseforge_mod_cmd,
            open_curseforge_mod_cmd,
            detect_java_cmd,
            download_java_runtime_cmd,
            prune_orphans_cmd,
            export_server_pack_cmd,
            diff_snapshot_files_cmd,
            cache_stats_cmd,
            get_settings_cmd,
            save_settings_cmd,
            clear_jar_cache_cmd,
            get_storage_breakdown_cmd,
            purge_storage_cmd,
            search_workspace_text_cmd,
            search_content_cmd,
            install_asset_cmd,
            get_mod_versions_cmd,
            add_mod_pinned_cmd,
            import_modpack_cmd,
            check_migration_cmd,
            execute_migration_cmd,
            update_pack_manifest_cmd,
            generate_modlist_cmd,
            generate_changelog_cmd,
            set_mod_meta_cmd,
            git_status_cmd,
            git_init_cmd,
            git_commit_cmd,
            git_stage_file_cmd,
            git_stage_all_cmd,
            git_unstage_file_cmd,
            git_unstage_all_cmd,
            git_discard_file_cmd,
            git_file_diff_cmd,
            git_commit_staged_cmd,
            git_checkout_branch_cmd,
            git_pull_cmd,
            git_push_cmd,
            git_stash_push_cmd,
            git_stash_pop_cmd,
            scan_studio_assets_cmd,
            scan_balance_audit_cmd,
            run_auto_headless_gear_dump_cmd,
            run_headless_gear_dump_cmd,
            write_kubejs_gear_dumper_cmd,
            write_damage_type_unification_cmd,
            write_gear_balance_patch_cmd,
            run_auto_smoke_test_cmd,
            run_auto_bisect_cmd,
            run_auto_bisect_oracle_cmd,
            run_diagnostic_suites_cmd,
            forensics_parse_log_cmd,
            forensics_parse_text_cmd,
            run_smoke_test_cmd,
            run_bisect_cmd,
            create_snapshot_cmd,
            rollback_snapshot_cmd,
            read_workspace_file_cmd,
            write_workspace_file_cmd,
            create_workspace_dir_cmd,
            delete_workspace_path_cmd,
            list_config_files_cmd,
            parse_config_file_cmd,
            save_config_entries_cmd,
            list_external_editors,
            open_file_in_app,
            list_log_files_cmd,
            read_log_file_cmd,
            run_workspace_command,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
