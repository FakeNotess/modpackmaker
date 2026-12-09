use modpack_core::adopt::{adopt_workspace, AdoptOutcome};
use modpack_core::bisect::{
    bisect_mods, run_auto_bisect, run_auto_bisect_with_oracle, BisectOracle, BisectResult,
};
use modpack_core::cache_db::{CacheIndex, CacheStats};
use modpack_core::config_editor::{
    audit_keybinds, export_default_keybinds_patch, list_config_files, parse_config_file,
    promote_serverconfig_to_default, save_config_entries, scan_config_scopes, ConfigEntry,
    ConfigFileInfo, ConfigScopeEntry, KeybindAuditReport, ParsedConfig,
};
use modpack_core::curseforge::unified_search;
use modpack_core::diagnostics_suite::{
    analyze_existing_spark_and_gc, diagnose_workspace, run_diagnostic_suites,
    run_spark_gc_stress_suite, scan_mcreator_mods, DiagnosticItem, MCreatorBadge,
    SparkStressReport, SuiteRunReport,
};
use modpack_core::export::{
    export_curseforge_zip, export_mrpack, export_server_pack, generate_changelog_markdown,
    generate_modlist_markdown, lint_publish_compliance, ExportOutcome, PublishComplianceReport,
};
use modpack_core::external_apps::{
    detect_external_apps, open_external_url, open_in_editor, open_in_git_or_terminal,
    open_in_launcher, DetectedExternalApps,
};
use modpack_core::forensics::{
    analyze_log_text_tier1, analyze_log_tier1, Tier1ForensicsReport,
};
use modpack_core::ftb_quests_i18n::{
    export_missing_locale_json, extract_ftb_quests_i18n, preview_ftb_quests_i18n,
    QuestI18nExtractResult, QuestI18nPreview,
};
use modpack_core::git_init::{init_modpack_git, is_git_repo};
use modpack_core::import::{import_modpack_archive, ImportOutcome};
use modpack_core::jar_index::{ensure_vanilla_jar_cached, read_indexed_entry_raw};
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
use modpack_core::patch_writer::PatchPreview;
use modpack_core::rcon::send_localhost_rcon;
use modpack_core::search::{search_workspace_text, TextMatch};
use modpack_core::settings::{
    clear_jar_cache, get_storage_breakdown, purge_storage, AppSettings, PurgeResult,
    StorageBreakdown,
};
use modpack_core::snapshot::{
    create_snapshot, diff_snapshot, diff_snapshot_files, list_snapshots, rollback_snapshot,
    FileDiffEntry, SnapshotDiff, SnapshotInfo,
};
use modpack_core::sync::{
    add_curseforge_mod, add_modrinth_mod, check_mod_removal_warnings, install_modrinth_asset,
    prune_orphan_mods, remove_mod, set_mod_meta, set_mod_pin, set_mod_side, sync_mods_dir,
    toggle_mod, update_all_mods, AddModOutcome, ModUpdateItem,
};
use modpack_core::tweaker::{
    scan_tweaker_workbench_with_base, tweak_ban_item, tweak_copy_raw_as_override,
    tweak_disable_placed_feature, tweak_modify_loot_table, tweak_override_structure_set,
    tweak_override_tag, tweak_patch_rpg_gear, tweak_remove_recipe, tweak_replace_recipe_input,
    tweak_unify_damage_types, tweak_unify_material, RpgGearPatchOpts, StructureSetOverrideOpts,
    TweakerReport,
};
use modpack_core::workspace::{
    list_instance_assets, list_workspace_tree, read_workspace_file, scan_launchers,
    toggle_instance_asset, InstanceAssetInfo, LauncherScanResult, WorkspaceNode,
};
use modpack_core::AppInfo;
use serde::{Deserialize, Serialize};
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

#[derive(Debug, Serialize)]
pub struct WorkspaceSnapshot {
    pub path: String,
    pub manifest: Option<PackManifest>,
    pub lock: Option<PackLock>,
    pub tree: Vec<WorkspaceNode>,
    pub snapshots: Vec<SnapshotInfo>,
    pub diagnostics: Vec<DiagnosticItem>,
    pub is_git_repo: bool,
}

#[derive(Debug, Deserialize)]
pub struct AddModOpts {
    pub path: String,
    pub mod_id: String,
    pub side: Side,
    #[serde(default)]
    pub platform: Option<String>,
    #[serde(default)]
    pub version_pin: Option<String>,
    #[serde(default)]
    pub mod_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SmokeTestOpts {
    pub path: String,
    #[serde(default)]
    pub server_jar: Option<String>,
    #[serde(default)]
    pub java_bin: Option<String>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct BisectOpts {
    pub path: String,
    #[serde(default)]
    pub server_jar: Option<String>,
    #[serde(default)]
    pub oracle: Option<BisectOracle>,
    #[serde(default)]
    pub java_bin: Option<String>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

#[tauri::command]
fn get_app_info() -> AppInfo {
    modpack_core::app_info()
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
        let git_repo = is_git_repo(&dir);

        Ok(WorkspaceSnapshot {
            path,
            manifest,
            lock,
            tree,
            snapshots,
            diagnostics,
            is_git_repo: git_repo,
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
async fn add_mod_cmd(app: AppHandle, opts: AddModOpts) -> Result<AddModOutcome, String> {
    let dir = PathBuf::from(&opts.path);
    let _ = create_snapshot(&dir, &format!("pre_add_{}", opts.mod_id));

    if opts
        .platform
        .as_deref()
        .is_some_and(|p| p.eq_ignore_ascii_case("curseforge"))
    {
        return install_curseforge_mod_internal(
            &app,
            &dir,
            &opts.mod_id,
            opts.mod_name.as_deref(),
            opts.side,
        )
        .await;
    }

    if let Some(pin) = opts.version_pin.as_deref().filter(|s| !s.trim().is_empty()) {
        return add_modrinth_mod(&dir, &opts.mod_id, opts.side, Some(pin))
            .await
            .map_err(|e| e.to_string());
    }

    // Primary: Modrinth. Cross-platform fallback: CurseForge -> mods/ if unavailable on Modrinth.
    match add_modrinth_mod(&dir, &opts.mod_id, opts.side, None).await {
        Ok(outcome) => Ok(outcome),
        Err(mr_err) => install_curseforge_mod_internal(
            &app,
            &dir,
            &opts.mod_id,
            opts.mod_name.as_deref(),
            opts.side,
        )
        .await
        .map_err(|cf_err| {
            format!("Not available on Modrinth ({mr_err}); CurseForge fallback: {cf_err}")
        }),
    }
}

#[tauri::command]
fn check_mod_removal_warnings_cmd(path: String, mod_id: String) -> Vec<String> {
    check_mod_removal_warnings(&PathBuf::from(path), &mod_id)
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
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", &uri])
            .spawn()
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
fn open_external_url_cmd(url: String) -> Result<(), String> {
    open_external_url(&url).map_err(|e| e.to_string())
}

async fn install_curseforge_mod_internal(
    app: &AppHandle,
    dir: &std::path::Path,
    mod_id: &str,
    mod_name: Option<&str>,
    side: Side,
) -> Result<AddModOutcome, String> {
    let has_api_key = std::env::var("CURSEFORGE_API_KEY")
        .ok()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
        || !AppSettings::load().curseforge_api_key.trim().is_empty();

    if has_api_key {
        match add_curseforge_mod(dir, mod_id, side).await {
            Ok(outcome) => return Ok(outcome),
            Err(e) => {
                let msg = e.to_string();
                if msg.contains("disallows third-party downloads") {
                    let _ = open_in_curseforge_app(mod_id, None);
                    return Err(format!(
                        "{msg} — Opened CurseForge automatically for `{mod_id}`."
                    ));
                }
                return Err(msg);
            }
        }
    }

    // No CurseForge API key configured: use bundled `packwiz` sidecar automatically
    let prev_lock = PackManifest::load(dir)
        .ok()
        .and_then(|m| PackLock::load_or_empty(dir, &m.mc_version, m.loader).ok());
    let prev_slugs: std::collections::HashSet<String> = prev_lock
        .map(|l| l.locked_mods.into_iter().map(|m| m.slug).collect())
        .unwrap_or_default();

    let trimmed_id = mod_id.trim();
    let is_numeric_id = !trimmed_id.is_empty() && trimmed_id.chars().all(|c| c.is_ascii_digit());
    let primary_args: Vec<String> = if is_numeric_id {
        vec![
            "curseforge".to_string(),
            "add".to_string(),
            "-y".to_string(),
            "--addon-id".to_string(),
            trimmed_id.to_string(),
        ]
    } else {
        vec![
            "curseforge".to_string(),
            "add".to_string(),
            "-y".to_string(),
            "--category".to_string(),
            "mc-mods".to_string(),
            trimmed_id.to_string(),
        ]
    };

    let sidecar = app
        .shell()
        .sidecar("packwiz")
        .map_err(|e| format!("Bundled packwiz sidecar unavailable: {e}"))?;
    let mut output = sidecar
        .current_dir(dir)
        .args(&primary_args)
        .output()
        .await
        .map_err(|e| format!("Failed running packwiz curseforge add: {e}"))?;

    if !output.status.success() {
        let first_text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
        .to_ascii_lowercase();
        if first_text.contains("no projects found") {
            if let Some(name) = mod_name.map(str::trim).filter(|s| !s.is_empty()) {
                if let Ok(retry_sidecar) = app.shell().sidecar("packwiz") {
                    if let Ok(retry_out) = retry_sidecar
                        .current_dir(dir)
                        .args(["curseforge", "add", "-y", &format!("{name} ")])
                        .output()
                        .await
                    {
                        output = retry_out;
                    }
                }
            }
        }
    }

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let combined_lower = format!("{stdout}\n{stderr}").to_ascii_lowercase();

    if !output.status.success() {
        if combined_lower.contains("third-party")
            || combined_lower.contains("manual")
            || combined_lower.contains("cannot be downloaded")
            || combined_lower.contains("distribution")
        {
            let _ = open_in_curseforge_app(mod_id, None);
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
    let manifest = PackManifest::load(dir).map_err(|e| e.to_string())?;
    let lock =
        PackLock::load_or_empty(dir, &manifest.mc_version, manifest.loader).map_err(|e| e.to_string())?;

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
            let _ = set_mod_side(dir, &m.slug, side);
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
    let _ = sync_mods_dir(dir, &downloadable_lock).await;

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
fn git_init_cmd(path: String) -> Result<String, String> {
    init_modpack_git(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_smoke_test_cmd(
    app: AppHandle,
    opts: SmokeTestOpts,
) -> Result<SmokeTestResult, String> {
    if let Some(jar) = opts.server_jar.filter(|s| !s.trim().is_empty()) {
        let path = opts.path;
        let java_bin = opts.java_bin;
        let timeout = opts.timeout_secs.unwrap_or(120);
        return tauri::async_runtime::spawn_blocking(move || {
            run_server_smoke_test(
                &PathBuf::from(path),
                &PathBuf::from(jar),
                java_bin.as_deref(),
                timeout,
            )
            .map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?;
    }

    emit_runtime_progress(
        &app,
        15,
        "Provisioning JRE & headless server for smoke test...",
        true,
    );
    let res = run_auto_smoke_test(
        &PathBuf::from(opts.path),
        opts.java_bin.as_deref(),
        opts.timeout_secs.unwrap_or(180),
    )
    .await;
    emit_runtime_progress(&app, 100, "", false);
    res.map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_bisect_cmd(app: AppHandle, opts: BisectOpts) -> Result<BisectResult, String> {
    if let Some(jar) = opts.server_jar.filter(|s| !s.trim().is_empty()) {
        let path = opts.path;
        let java_bin = opts.java_bin;
        let timeout = opts.timeout_secs.unwrap_or(120);
        return tauri::async_runtime::spawn_blocking(move || {
            bisect_mods(
                &PathBuf::from(path),
                &PathBuf::from(jar),
                java_bin.as_deref(),
                timeout,
            )
            .map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?;
    }

    emit_runtime_progress(
        &app,
        15,
        "Provisioning JRE & headless runner for auto-bisect...",
        true,
    );
    let timeout = opts.timeout_secs.unwrap_or(180);
    let res = match opts.oracle {
        Some(oracle) => {
            run_auto_bisect_with_oracle(
                &PathBuf::from(opts.path),
                opts.java_bin.as_deref(),
                timeout,
                oracle,
            )
            .await
        }
        None => run_auto_bisect(&PathBuf::from(opts.path), opts.java_bin.as_deref(), timeout).await,
    };
    emit_runtime_progress(&app, 100, "", false);
    res.map_err(|e| e.to_string())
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

#[tauri::command]
fn detect_external_apps_cmd() -> DetectedExternalApps {
    detect_external_apps()
}

#[tauri::command]
fn list_external_editors() -> Vec<ExternalEditor> {
    detect_external_apps()
        .editors
        .into_iter()
        .filter(|e| e.available)
        .map(|e| ExternalEditor {
            id: e.id,
            label: e.label,
        })
        .collect()
}

#[tauri::command]
fn open_in_editor_cmd(
    path: String,
    relative_path: Option<String>,
    editor_id: Option<String>,
    line: Option<usize>,
    col: Option<usize>,
) -> Result<String, String> {
    let base = PathBuf::from(&path);
    let target = match relative_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(rel_str) => {
            let rel = std::path::Path::new(rel_str);
            if rel.is_absolute()
                || rel
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return Err(format!("Invalid relative path: {rel_str}"));
            }
            base.join(rel)
        }
        None => base,
    };
    let pref = editor_id.or_else(|| {
        let s = AppSettings::load().preferred_editor;
        if s.is_empty() || s == "auto" {
            None
        } else {
            Some(s)
        }
    });
    open_in_editor(&target, pref.as_deref(), line, col).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_in_launcher_cmd(path: String, launcher_id: Option<String>) -> Result<String, String> {
    let pref = launcher_id.or_else(|| {
        let s = AppSettings::load().preferred_launcher;
        if s.is_empty() || s == "auto" {
            None
        } else {
            Some(s)
        }
    });
    open_in_launcher(&PathBuf::from(path), pref.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_in_git_or_terminal_cmd(path: String, client_id: Option<String>) -> Result<String, String> {
    let pref = client_id.or_else(|| {
        let s = AppSettings::load().preferred_git_client;
        if s.is_empty() || s == "auto" {
            None
        } else {
            Some(s)
        }
    });
    open_in_git_or_terminal(&PathBuf::from(path), pref.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_file_in_app(
    path: String,
    relative_path: String,
    editor_id: String,
) -> Result<(), String> {
    open_in_editor_cmd(path, Some(relative_path), Some(editor_id), None, None).map(|_| ())
}

#[tauri::command]
fn lint_publish_compliance_cmd(
    path: String,
    target_format: String,
) -> Result<PublishComplianceReport, String> {
    lint_publish_compliance(&PathBuf::from(path), &target_format).map_err(|e| e.to_string())
}

#[tauri::command]
async fn scan_mcreator_mods_cmd(
    path: String,
) -> Result<std::collections::HashMap<String, MCreatorBadge>, String> {
    tauri::async_runtime::spawn_blocking(move || scan_mcreator_mods(&PathBuf::from(path)))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn scan_config_scopes_cmd(path: String) -> Result<Vec<ConfigScopeEntry>, String> {
    scan_config_scopes(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn promote_serverconfig_cmd(
    path: String,
    save_name: String,
    filename: String,
    skip_snapshot: Option<bool>,
) -> Result<String, String> {
    promote_serverconfig_to_default(
        &PathBuf::from(path),
        &save_name,
        &filename,
        skip_snapshot.unwrap_or(false),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn audit_keybinds_cmd(path: String) -> Result<KeybindAuditReport, String> {
    audit_keybinds(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn export_keybinds_patch_cmd(
    path: String,
    overrides: Vec<(String, String)>,
    skip_snapshot: Option<bool>,
) -> Result<String, String> {
    export_default_keybinds_patch(
        &PathBuf::from(path),
        &overrides,
        skip_snapshot.unwrap_or(false),
    )
    .map_err(|e| e.to_string())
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

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TweakerAction {
    RemoveRecipe {
        recipe_id: String,
    },
    ReplaceInput {
        from_item: String,
        to_item: String,
    },
    UnifyMaterial {
        material: String,
        canonical_mod: String,
        target_mode: String,
    },
    BanItem {
        item_id: String,
    },
    OverrideTag {
        category: String,
        tag_id: String,
        values: Vec<String>,
        replace: bool,
    },
    OverrideStructureSet {
        source: String,
        rel_path: String,
        is_override: bool,
        new_salt: Option<i64>,
        new_spacing: Option<i64>,
        new_separation: Option<i64>,
    },
    DisablePlacedFeature {
        feature_id: String,
    },
    ModifyLoot {
        table_id: String,
        item_id: String,
        action: String,
        weight_multiplier: Option<f64>,
    },
    PatchRpgGear {
        item_id: String,
        attack_damage: Option<f64>,
        attack_speed: Option<f64>,
        armor: Option<f64>,
        toughness: Option<f64>,
        durability: Option<u32>,
    },
    UnifyDamageTypes {
        family: String,
        damage_type_ids: Vec<String>,
        include_kubejs_hook: bool,
    },
    CopyRawOverride {
        source: String,
        rel_path: String,
        is_override: bool,
    },
}

#[tauri::command]
async fn tweaker_scan_cmd(path: String) -> Result<TweakerReport, String> {
    let dir = PathBuf::from(&path);
    let mc_version = PackManifest::load(&dir)
        .map(|m| m.mc_version)
        .unwrap_or_else(|_| "1.21.1".to_string());
    let _ = ensure_vanilla_jar_cached(&mc_version).await;
    tauri::async_runtime::spawn_blocking(move || {
        scan_tweaker_workbench_with_base(&dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn tweaker_read_raw_cmd(
    path: String,
    source: String,
    rel_path: String,
    is_override: bool,
) -> Result<String, String> {
    read_indexed_entry_raw(&PathBuf::from(path), &source, &rel_path, is_override)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn tweaker_apply_cmd(
    path: String,
    action: TweakerAction,
    dry_run: bool,
    skip_snapshot: Option<bool>,
) -> Result<Vec<PatchPreview>, String> {
    let dir = PathBuf::from(&path);
    let skip = skip_snapshot.unwrap_or(false);
    match action {
        TweakerAction::RemoveRecipe { recipe_id } => {
            tweak_remove_recipe(&dir, &recipe_id, dry_run, skip).map(|p| vec![p])
        }
        TweakerAction::ReplaceInput { from_item, to_item } => {
            tweak_replace_recipe_input(&dir, &from_item, &to_item, dry_run, skip).map(|p| vec![p])
        }
        TweakerAction::UnifyMaterial {
            material,
            canonical_mod,
            target_mode,
        } => tweak_unify_material(&dir, &material, &canonical_mod, &target_mode, dry_run, skip)
            .map(|p| vec![p]),
        TweakerAction::BanItem { item_id } => tweak_ban_item(&dir, &item_id, dry_run, skip),
        TweakerAction::OverrideTag {
            category,
            tag_id,
            values,
            replace,
        } => tweak_override_tag(&dir, &category, &tag_id, &values, replace, dry_run, skip)
            .map(|p| vec![p]),
        TweakerAction::OverrideStructureSet {
            source,
            rel_path,
            is_override,
            new_salt,
            new_spacing,
            new_separation,
        } => tweak_override_structure_set(
            &dir,
            &StructureSetOverrideOpts {
                source,
                rel_path,
                is_override,
                new_salt,
                new_spacing,
                new_separation,
                dry_run,
                skip_snapshot: skip,
            },
        )
        .map(|p| vec![p]),
        TweakerAction::DisablePlacedFeature { feature_id } => {
            tweak_disable_placed_feature(&dir, &feature_id, dry_run, skip).map(|p| vec![p])
        }
        TweakerAction::ModifyLoot {
            table_id,
            item_id,
            action,
            weight_multiplier,
        } => tweak_modify_loot_table(&dir, &table_id, &item_id, &action, weight_multiplier, dry_run, skip)
            .map(|p| vec![p]),
        TweakerAction::PatchRpgGear {
            item_id,
            attack_damage,
            attack_speed,
            armor,
            toughness,
            durability,
        } => tweak_patch_rpg_gear(
            &dir,
            &RpgGearPatchOpts {
                item_id,
                attack_damage,
                attack_speed,
                armor,
                toughness,
                durability,
                dry_run,
                skip_snapshot: skip,
            },
        )
        .map(|p| vec![p]),
        TweakerAction::UnifyDamageTypes {
            family,
            damage_type_ids,
            include_kubejs_hook,
        } => tweak_unify_damage_types(&dir, &family, &damage_type_ids, include_kubejs_hook, dry_run, skip),
        TweakerAction::CopyRawOverride {
            source,
            rel_path,
            is_override,
        } => tweak_copy_raw_as_override(&dir, &source, &rel_path, is_override, dry_run, skip)
            .map(|p| vec![p]),
    }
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
async fn rcon_send_command_cmd(
    command: String,
    port: Option<u16>,
    password: Option<String>,
) -> Result<String, String> {
    let settings = AppSettings::load();
    let p = port.unwrap_or(settings.rcon_port);
    let pw = password.unwrap_or(settings.rcon_password);
    send_localhost_rcon(p, &pw, &command)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn analyze_spark_gc_cmd(path: String) -> Result<SparkStressReport, String> {
    tauri::async_runtime::spawn_blocking(move || analyze_existing_spark_and_gc(&PathBuf::from(path)))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_spark_stress_cmd(
    app: AppHandle,
    path: String,
    java_bin: Option<String>,
    duration_secs: Option<u64>,
    chunk_radius: Option<i32>,
    entity_count: Option<usize>,
) -> Result<SparkStressReport, String> {
    emit_runtime_progress(
        &app,
        15,
        "Staging isolated Spark + GC stress runner over localhost RCON...",
        true,
    );
    let res = run_spark_gc_stress_suite(
        &PathBuf::from(path),
        java_bin.as_deref(),
        duration_secs.unwrap_or(45),
        chunk_radius.unwrap_or(64),
        entity_count.unwrap_or(10),
    )
    .await;
    emit_runtime_progress(&app, 100, "", false);
    res.map_err(|e| e.to_string())
}

#[tauri::command]
fn preview_quests_i18n_cmd(path: String) -> Result<QuestI18nPreview, String> {
    preview_ftb_quests_i18n(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn extract_quests_i18n_cmd(
    path: String,
    skip_snapshot: Option<bool>,
) -> Result<QuestI18nExtractResult, String> {
    extract_ftb_quests_i18n(&PathBuf::from(path), skip_snapshot.unwrap_or(false))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn export_missing_locale_json_cmd(
    path: String,
    locale: String,
    output_path: Option<String>,
) -> Result<String, String> {
    let json_text =
        export_missing_locale_json(&PathBuf::from(path), &locale).map_err(|e| e.to_string())?;
    if let Some(out) = output_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        std::fs::write(out, &json_text).map_err(|e| e.to_string())?;
    }
    Ok(json_text)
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
            scan_launcher_locations,
            reveal_in_explorer,
            sync_workspace_cmd,
            open_workspace,
            init_workspace,
            adopt_workspace_cmd,
            add_mod_cmd,
            check_mod_removal_warnings_cmd,
            remove_mod_from_workspace,
            toggle_mod_in_workspace,
            set_mod_pin_cmd,
            set_mod_side_cmd,
            diff_snapshot_cmd,
            update_mods_cmd,
            export_mrpack_cmd,
            export_curseforge_zip_cmd,
            list_instance_assets_cmd,
            toggle_instance_asset_cmd,
            open_curseforge_mod_cmd,
            open_external_url_cmd,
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
            import_modpack_cmd,
            check_migration_cmd,
            execute_migration_cmd,
            update_pack_manifest_cmd,
            generate_modlist_cmd,
            generate_changelog_cmd,
            set_mod_meta_cmd,
            git_init_cmd,
            tweaker_scan_cmd,
            tweaker_read_raw_cmd,
            tweaker_apply_cmd,
            run_diagnostic_suites_cmd,
            analyze_spark_gc_cmd,
            run_spark_stress_cmd,
            rcon_send_command_cmd,
            preview_quests_i18n_cmd,
            extract_quests_i18n_cmd,
            export_missing_locale_json_cmd,
            forensics_parse_log_cmd,
            forensics_parse_text_cmd,
            run_smoke_test_cmd,
            run_bisect_cmd,
            create_snapshot_cmd,
            rollback_snapshot_cmd,
            read_workspace_file_cmd,
            list_config_files_cmd,
            parse_config_file_cmd,
            save_config_entries_cmd,
            scan_config_scopes_cmd,
            promote_serverconfig_cmd,
            audit_keybinds_cmd,
            export_keybinds_patch_cmd,
            detect_external_apps_cmd,
            open_in_editor_cmd,
            open_in_launcher_cmd,
            open_in_git_or_terminal_cmd,
            lint_publish_compliance_cmd,
            scan_mcreator_mods_cmd,
            list_external_editors,
            open_file_in_app,
            list_log_files_cmd,
            read_log_file_cmd,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
