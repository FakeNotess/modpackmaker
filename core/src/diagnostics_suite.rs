use crate::cache_db::CacheIndex;
use crate::error::Result;
use crate::manifest::{PackLock, PackManifest};
use crate::model::Side;
use crate::rcon::{find_ephemeral_localhost_port, generate_session_rcon_password, RconClient};
use crate::server_runner::{
    cleanup_runner_temp_files, ensure_java_for_mc, ensure_managed_server,
    ensure_spark_in_runner_mods, gc_logging_jvm_args, recommended_java_major,
    stage_workspace_into_runner, write_stress_server_properties,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use zip::ZipArchive;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticItem {
    pub severity: Severity,
    pub source: String,
    pub message: String,
    pub suggestion: Option<String>,
    #[serde(default)]
    pub related_mod: Option<String>,
}

/// Inspect workspace integrity (`pack.toml`, `index.toml`, `mods/`) and parse `logs/latest.log`
/// + newest crash report if present, mapping log errors to installed mods when possible.
pub fn diagnose_workspace(workspace_dir: &Path) -> Vec<DiagnosticItem> {
    let mut items = Vec::new();
    let mut installed_slugs: Vec<String> = Vec::new();

    if let Ok(manifest) = PackManifest::load(workspace_dir) {
        installed_slugs = manifest
            .mods
            .iter()
            .filter(|m| m.enabled)
            .map(|m| m.slug.clone())
            .collect();

        let lock =
            PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader).ok();
        let mods_dir = workspace_dir.join("mods");

        if let Some(lock) = &lock {
            let mut seen_slugs: HashMap<String, String> = HashMap::new();
            for m in &manifest.mods {
                let norm = m.slug.to_ascii_lowercase();
                if let Some(prev_platform) = seen_slugs.insert(norm, m.platform.to_string()) {
                    items.push(DiagnosticItem {
                        severity: Severity::Warning,
                        source: "pack.toml".to_string(),
                        message: format!(
                            "Duplicate mod `{}` listed from both {} and {}",
                            m.name, prev_platform, m.platform
                        ),
                        suggestion: Some(
                            "Remove one of the duplicate entries to avoid mod ID collisions."
                                .to_string(),
                        ),
                        related_mod: Some(m.slug.clone()),
                    });
                }
            }

            let root_ids: HashSet<&str> =
                manifest.mods.iter().map(|m| m.project_id.as_str()).collect();
            let active_slugs: HashSet<&str> = manifest
                .mods
                .iter()
                .filter(|m| m.enabled)
                .map(|m| m.slug.as_str())
                .collect();
            for lm in &lock.locked_mods {
                if !root_ids.contains(lm.project_id.as_str()) {
                    let still_needed = lm
                        .required_by
                        .iter()
                        .any(|parent| active_slugs.contains(parent.as_str()));
                    if !still_needed {
                        items.push(DiagnosticItem {
                            severity: Severity::Info,
                            source: "index.toml".to_string(),
                            message: format!(
                                "Orphaned dependency library: `{}` ({})",
                                lm.name, lm.filename
                            ),
                            suggestion: Some(
                                "Run `modpack prune` or use Prune Orphans to remove unused libraries."
                                    .to_string(),
                            ),
                            related_mod: Some(lm.slug.clone()),
                        });
                    }
                }
            }

            let mut expected_files = HashSet::new();
            for m in &lock.locked_mods {
                let expected_name = if m.enabled {
                    m.filename.clone()
                } else {
                    format!("{}.disabled", m.filename)
                };
                expected_files.insert(expected_name.clone());
                if !mods_dir.join(&expected_name).exists() {
                    items.push(DiagnosticItem {
                        severity: Severity::Error,
                        source: "sync".to_string(),
                        message: format!(
                            "Missing mod file in mods/: `{expected_name}` ({})",
                            m.name
                        ),
                        suggestion: Some(
                            "Run `modpack sync` or click Sync to download missing jars.".to_string(),
                        ),
                        related_mod: Some(m.slug.clone()),
                    });
                }
            }

            if let Ok(entries) = fs::read_dir(&mods_dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if (name.ends_with(".jar") || name.ends_with(".jar.disabled"))
                        && !expected_files.contains(&name)
                    {
                        items.push(DiagnosticItem {
                            severity: Severity::Warning,
                            source: "mods/".to_string(),
                            message: format!("Untracked jar in mods/: `{name}`"),
                            suggestion: Some(
                                "Run `modpack adopt` or click Adopt to track it in pack.toml."
                                    .to_string(),
                            ),
                            related_mod: None,
                        });
                    }
                }
            }
        }
    }

    let latest_log = workspace_dir.join("logs").join("latest.log");
    if latest_log.is_file() {
        if let Ok(text) = fs::read_to_string(&latest_log) {
            parse_log_text(&text, "logs/latest.log", &installed_slugs, &mut items);
        }
    }

    let crash_dir = workspace_dir.join("crash-reports");
    if crash_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&crash_dir) {
            let mut files: Vec<_> = entries
                .flatten()
                .filter(|e| e.path().is_file())
                .collect();
            files.sort_by_key(|e| e.file_name());
            if let Some(newest) = files.last() {
                if let Ok(text) = fs::read_to_string(newest.path()) {
                    let src = format!("crash-reports/{}", newest.file_name().to_string_lossy());
                    parse_log_text(&text, &src, &installed_slugs, &mut items);
                }
            }
        }
    }

    items
}

fn find_mentioned_mod(line: &str, installed_slugs: &[String]) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    installed_slugs
        .iter()
        .find(|slug| slug.len() >= 3 && lower.contains(&slug.to_ascii_lowercase()))
        .cloned()
}

fn parse_log_text(
    text: &str,
    source: &str,
    installed_slugs: &[String],
    out: &mut Vec<DiagnosticItem>,
) {
    for line in text.lines() {
        let related_mod = find_mentioned_mod(line, installed_slugs);
        if line.contains("Missing or unsupported mandatory dependencies")
            || line.contains("Mod resolution failed")
            || line.contains("requires any version of")
        {
            out.push(DiagnosticItem {
                severity: Severity::Error,
                source: source.to_string(),
                message: line.trim().to_string(),
                suggestion: Some(
                    "Install the missing dependency mod or check Minecraft/loader compatibility."
                        .to_string(),
                ),
                related_mod,
            });
        } else if line.contains("MixinApplyError")
            || line.contains("MixinTargetAlreadyLoadedException")
        {
            out.push(DiagnosticItem {
                severity: Severity::Error,
                source: source.to_string(),
                message: line.trim().to_string(),
                suggestion: Some(
                    "Two mods are conflicting on the same mixin target; try updating or disabling one."
                        .to_string(),
                ),
                related_mod,
            });
        } else if line.contains("UnsupportedClassVersionError") {
            out.push(DiagnosticItem {
                severity: Severity::Error,
                source: source.to_string(),
                message: line.trim().to_string(),
                suggestion: Some(
                    "Java version mismatch — switch the launcher instance to Java 17 or Java 21."
                        .to_string(),
                ),
                related_mod,
            });
        } else if line.contains("invalid dist DEDICATED_SERVER") {
            out.push(DiagnosticItem {
                severity: Severity::Error,
                source: source.to_string(),
                message: line.trim().to_string(),
                suggestion: Some(
                    "A client-only mod was loaded on a server; tag it as `client` side.".to_string(),
                ),
                related_mod,
            });
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuiteIssue {
    pub severity: String, // "error" | "warning" | "info"
    pub suite: String,    // "lint" | "scripts" | "stress" | "parity"
    pub culprit_mod: Option<String>,
    pub file_path: Option<String>,
    pub line: Option<usize>,
    pub message: String,
    pub suggested_fix: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuiteRunReport {
    pub suites_run: Vec<String>,
    pub issues: Vec<SuiteIssue>,
    pub error_count: usize,
    pub warning_count: usize,
    pub avg_mspt: Option<f64>,
    pub p95_mspt: Option<f64>,
}

/// Run one or more automated diagnostic suites (`lint`, `scripts`, `stress`, `parity`, or `all`).
pub fn run_diagnostic_suites(
    workspace_dir: &Path,
    suites: &[String],
    mspt_threshold: f64,
) -> SuiteRunReport {
    let want_all = suites.is_empty() || suites.iter().any(|s| s.eq_ignore_ascii_case("all"));
    let want = |name: &str| want_all || suites.iter().any(|s| s.eq_ignore_ascii_case(name));

    let mut suites_run = Vec::new();
    let mut issues = Vec::new();
    let mut avg_mspt = None;
    let mut p95_mspt = None;

    if want("lint") {
        suites_run.push("lint".to_string());
        run_suite_a_lint(workspace_dir, &mut issues);
    }
    if want("scripts") {
        suites_run.push("scripts".to_string());
        run_suite_b_scripts_and_recipes(workspace_dir, &mut issues);
    }
    if want("stress") {
        suites_run.push("stress".to_string());
        let (avg, p95) = run_suite_c_stress_analysis(workspace_dir, mspt_threshold, &mut issues);
        avg_mspt = avg;
        p95_mspt = p95;
    }
    if want("parity") {
        suites_run.push("parity".to_string());
        run_suite_e_parity(workspace_dir, &mut issues);
    }

    let error_count = issues.iter().filter(|i| i.severity == "error").count();
    let warning_count = issues.iter().filter(|i| i.severity == "warning").count();

    SuiteRunReport {
        suites_run,
        issues,
        error_count,
        warning_count,
        avg_mspt,
        p95_mspt,
    }
}

// ============================================================================
// Suite A: Static Pre-Flight Linter (Sub-Second, No JVM Required)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MCreatorBadge {
    pub jar_name: String,
    pub mod_id: String,
    pub risk: String, // "low" | "medium" | "high"
    pub signals: Vec<String>,
}

struct JarModMeta {
    jar_name: String,
    mod_ids: Vec<String>,
    required_deps: Vec<String>,
    client_only: bool,
    has_client_mixin_ref: bool,
    is_mcreator: bool,
    mcreator_risk: Option<String>,
    mcreator_signals: Vec<String>,
}

/// Scan `mods/*.jar` and return MCreator badges keyed by mod slug (from lockfile) and mod ID.
pub fn scan_mcreator_mods(workspace_dir: &Path) -> HashMap<String, MCreatorBadge> {
    let mut map = HashMap::new();
    let manifest = PackManifest::load(workspace_dir).ok();
    let lock = manifest
        .as_ref()
        .and_then(|m| PackLock::load_or_empty(workspace_dir, &m.mc_version, m.loader).ok());
    let slug_by_filename: HashMap<String, String> = lock
        .as_ref()
        .map(|l| {
            l.locked_mods
                .iter()
                .map(|m| (m.filename.clone(), m.slug.clone()))
                .collect()
        })
        .unwrap_or_default();

    let mods_dir = workspace_dir.join("mods");
    if let Ok(entries) = fs::read_dir(&mods_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if !p.is_file() || !name.ends_with(".jar") {
                continue;
            }
            let meta = parse_jar_lint_meta(&p, &name);
            if meta.is_mcreator {
                let primary_id = meta
                    .mod_ids
                    .first()
                    .cloned()
                    .unwrap_or_else(|| name.trim_end_matches(".jar").to_string());
                let badge = MCreatorBadge {
                    jar_name: name.clone(),
                    mod_id: primary_id.clone(),
                    risk: meta.mcreator_risk.unwrap_or_else(|| "low".to_string()),
                    signals: meta.mcreator_signals,
                };
                map.insert(primary_id, badge.clone());
                if let Some(slug) = slug_by_filename.get(&name) {
                    map.insert(slug.clone(), badge);
                }
            }
        }
    }
    map
}

fn run_suite_a_lint(workspace_dir: &Path, out: &mut Vec<SuiteIssue>) {
    let manifest = PackManifest::load(workspace_dir).ok();
    let lock = manifest
        .as_ref()
        .and_then(|m| PackLock::load_or_empty(workspace_dir, &m.mc_version, m.loader).ok());

    let side_by_filename: HashMap<String, (Side, String)> = lock
        .as_ref()
        .map(|l| {
            l.locked_mods
                .iter()
                .map(|m| (m.filename.clone(), (m.side, m.slug.clone())))
                .collect()
        })
        .unwrap_or_default();

    // 0. Workspace manifest/lockfile/mods integrity checks (duplicate slugs, missing jars, orphan deps)
    if let (Some(m), Some(l)) = (&manifest, &lock) {
        let mods_dir = workspace_dir.join("mods");
        let mut seen_slugs: HashMap<String, String> = HashMap::new();
        for entry in &m.mods {
            let norm = entry.slug.to_ascii_lowercase();
            if let Some(prev_platform) = seen_slugs.insert(norm, entry.platform.to_string()) {
                out.push(SuiteIssue {
                    severity: "warning".to_string(),
                    suite: "lint".to_string(),
                    culprit_mod: Some(entry.slug.clone()),
                    file_path: Some("pack.toml".to_string()),
                    line: None,
                    message: format!(
                        "Duplicate mod `{}` listed from both {} and {}",
                        entry.name, prev_platform, entry.platform
                    ),
                    suggested_fix: Some(
                        "Remove one of the duplicate entries to avoid mod ID collisions."
                            .to_string(),
                    ),
                });
            }
        }

        let root_ids: HashSet<&str> = m.mods.iter().map(|entry| entry.project_id.as_str()).collect();
        let active_slugs: HashSet<&str> = m
            .mods
            .iter()
            .filter(|entry| entry.enabled)
            .map(|entry| entry.slug.as_str())
            .collect();
        for lm in &l.locked_mods {
            if !root_ids.contains(lm.project_id.as_str()) {
                let still_needed = lm
                    .required_by
                    .iter()
                    .any(|parent| active_slugs.contains(parent.as_str()));
                if !still_needed {
                    out.push(SuiteIssue {
                        severity: "info".to_string(),
                        suite: "lint".to_string(),
                        culprit_mod: Some(lm.slug.clone()),
                        file_path: Some("index.toml".to_string()),
                        line: None,
                        message: format!(
                            "Orphaned dependency library: `{}` ({})",
                            lm.name, lm.filename
                        ),
                        suggested_fix: Some(
                            "Run `modpack prune` or use Prune Orphans to remove unused libraries."
                                .to_string(),
                        ),
                    });
                }
            }

            let expected_name = if lm.enabled {
                lm.filename.clone()
            } else {
                format!("{}.disabled", lm.filename)
            };
            if !mods_dir.join(&expected_name).exists() {
                out.push(SuiteIssue {
                    severity: "error".to_string(),
                    suite: "lint".to_string(),
                    culprit_mod: Some(lm.slug.clone()),
                    file_path: Some(format!("mods/{expected_name}")),
                    line: None,
                    message: format!(
                        "Missing mod file in mods/: `{expected_name}` ({})",
                        lm.name
                    ),
                    suggested_fix: Some(
                        "Run `modpack sync` or click Sync to download missing jars.".to_string(),
                    ),
                });
            }
        }
    }

    // 1. Scan mods/*.jar for duplicate IDs, missing hard dependencies, and client-only leaks
    let mods_dir = workspace_dir.join("mods");
    let mut parsed_jars: Vec<JarModMeta> = Vec::new();
    let mut id_owners: HashMap<String, Vec<String>> = HashMap::new();

    if let Ok(entries) = fs::read_dir(&mods_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if !path.is_file() || !name.ends_with(".jar") {
                continue;
            }
            let meta = parse_jar_lint_meta(&path, &name);
            for id in &meta.mod_ids {
                id_owners.entry(id.clone()).or_default().push(name.clone());
            }
            parsed_jars.push(meta);
        }
    }

    // Duplicate mod IDs
    for (mod_id, jars) in &id_owners {
        if jars.len() > 1 {
            out.push(SuiteIssue {
                severity: "error".to_string(),
                suite: "lint".to_string(),
                culprit_mod: Some(mod_id.clone()),
                file_path: Some(format!("mods/{}", jars[0])),
                line: None,
                message: format!(
                    "Duplicate mod ID `{mod_id}` provided by multiple JARs: {}",
                    jars.join(", ")
                ),
                suggested_fix: Some("Remove one of the duplicate mod JARs from mods/.".to_string()),
            });
        }
    }

    // Missing hard dependencies & client-only mod leak detector
    let installed_ids: HashSet<&str> = id_owners.keys().map(String::as_str).collect();
    for jar in &parsed_jars {
        let primary_id = jar
            .mod_ids
            .first()
            .cloned()
            .unwrap_or_else(|| jar.jar_name.clone());

        for dep in &jar.required_deps {
            if !installed_ids.contains(dep.as_str()) {
                out.push(SuiteIssue {
                    severity: "error".to_string(),
                    suite: "lint".to_string(),
                    culprit_mod: Some(primary_id.clone()),
                    file_path: Some(format!("mods/{}", jar.jar_name)),
                    line: None,
                    message: format!(
                        "Mod `{primary_id}` ({}) requires missing hard dependency `{dep}`.",
                        jar.jar_name
                    ),
                    suggested_fix: Some(format!("Install `{dep}` via Mod Manager or `modpack add {dep}`.")),
                });
            }
        }

        if jar.client_only || jar.has_client_mixin_ref {
            let (side, slug) = side_by_filename
                .get(&jar.jar_name)
                .cloned()
                .unwrap_or((Side::Both, primary_id.clone()));
            if side != Side::Client {
                out.push(SuiteIssue {
                    severity: "warning".to_string(),
                    suite: "lint".to_string(),
                    culprit_mod: Some(slug.clone()),
                    file_path: Some(format!("mods/{}", jar.jar_name)),
                    line: None,
                    message: format!(
                        "Client-only mod `{slug}` ({}) is marked side=`{side}` and may crash dedicated servers.",
                        jar.jar_name
                    ),
                    suggested_fix: Some(format!(
                        "Set side to `client` for `{slug}` so server exports exclude it."
                    )),
                });
            }
        }

        if jar.is_mcreator && jar.mcreator_risk.as_deref() == Some("high") {
            let slug = side_by_filename
                .get(&jar.jar_name)
                .map(|(_, s)| s.clone())
                .unwrap_or_else(|| primary_id.clone());
            out.push(SuiteIssue {
                severity: "warning".to_string(),
                suite: "lint".to_string(),
                culprit_mod: Some(slug.clone()),
                file_path: Some(format!("mods/{}", jar.jar_name)),
                line: None,
                message: format!(
                    "High-risk MCreator mod `{slug}` ({}) contains worldgen/entity/block-entity code ({}).",
                    jar.jar_name,
                    jar.mcreator_signals.join(", ")
                ),
                suggested_fix: Some(
                    "Audit server tick performance & chunk generation stability with Suite C stress test before shipping."
                        .to_string(),
                ),
            });
        }
    }

    // 1b. Version-aware Performance Mod Advisor & JVM/GC sanity checks
    if let Some(m) = &manifest {
        let mut all_ids: HashSet<String> = installed_ids.iter().map(|s| (*s).to_string()).collect();
        for entry in &m.mods {
            if entry.enabled {
                all_ids.insert(entry.slug.to_ascii_lowercase());
            }
        }
        let jvm_text = read_workspace_jvm_args(workspace_dir);
        advise_performance_mods(m, &all_ids, jvm_text.as_deref(), out);
    }

    // 2. Validate JSON / JSON5 / TOML / SNBT syntax across config/, defaultconfigs/, kubejs/, datapacks/
    for folder in ["config", "defaultconfigs", "kubejs", "datapacks"] {
        let dir = workspace_dir.join(folder);
        if dir.is_dir() {
            validate_dir_syntax(workspace_dir, &dir, out);
        }
    }

    // 3. Validate datapack `pack.mcmeta` `pack_format` vs target MC version
    if let Some(m) = &manifest {
        let expected_fmt = expected_datapack_format(&m.mc_version);
        let dp_dir = workspace_dir.join("datapacks");
        if let Ok(entries) = fs::read_dir(&dp_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    let mcmeta = p.join("pack.mcmeta");
                    if let Ok(raw) = fs::read_to_string(&mcmeta) {
                        check_pack_mcmeta(
                            workspace_dir,
                            &mcmeta,
                            &raw,
                            &m.mc_version,
                            expected_fmt,
                            out,
                        );
                    }
                }
            }
        }
    }
}

fn parse_jar_lint_meta(jar_path: &Path, jar_name: &str) -> JarModMeta {
    let mut meta = JarModMeta {
        jar_name: jar_name.to_string(),
        mod_ids: Vec::new(),
        required_deps: Vec::new(),
        client_only: false,
        has_client_mixin_ref: false,
        is_mcreator: false,
        mcreator_risk: None,
        mcreator_signals: Vec::new(),
    };
    let Ok(file) = fs::File::open(jar_path) else {
        return meta;
    };
    let Ok(mut zip) = ZipArchive::new(file) else {
        return meta;
    };
    let mut meta_mentions_mcreator = false;

    // Fabric / Quilt
    if let Ok(mut entry) = zip.by_name("fabric.mod.json") {
        let mut raw = String::new();
        if entry.read_to_string(&mut raw).is_ok() {
            if raw.to_ascii_lowercase().contains("mcreator") {
                meta_mentions_mcreator = true;
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(id) = val.get("id").and_then(|v| v.as_str()) {
                    meta.mod_ids.push(id.to_ascii_lowercase());
                }
                if val.get("environment").and_then(|v| v.as_str()) == Some("client") {
                    meta.client_only = true;
                }
                if let Some(deps) = val.get("depends").and_then(|v| v.as_object()) {
                    for k in deps.keys() {
                        let lower = k.to_ascii_lowercase();
                        if !is_builtin_dep(&lower) {
                            meta.required_deps.push(lower);
                        }
                    }
                }
            }
        }
    }

    // NeoForge / Forge
    for toml_name in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Ok(mut entry) = zip.by_name(toml_name) {
            let mut raw = String::new();
            if entry.read_to_string(&mut raw).is_ok() {
                if raw.to_ascii_lowercase().contains("mcreator") {
                    meta_mentions_mcreator = true;
                }
                if let Ok(val) = toml::from_str::<toml::Value>(&raw) {
                    if val
                        .get("clientSideOnly")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                    {
                        meta.client_only = true;
                    }
                    if let Some(mods) = val.get("mods").and_then(|v| v.as_array()) {
                        for m in mods {
                            if let Some(id) = m.get("modId").and_then(|v| v.as_str()) {
                                meta.mod_ids.push(id.to_ascii_lowercase());
                            }
                        }
                    }
                    if let Some(dep_tbl) = val.get("dependencies").and_then(|v| v.as_table()) {
                        for list in dep_tbl.values() {
                            if let Some(arr) = list.as_array() {
                                for d in arr {
                                    let mandatory = d
                                        .get("mandatory")
                                        .and_then(|v| v.as_bool())
                                        .unwrap_or(false);
                                    let req_type = d
                                        .get("type")
                                        .and_then(|v| v.as_str())
                                        .map(|s| s.eq_ignore_ascii_case("required"))
                                        .unwrap_or(false);
                                    let side_client = d
                                        .get("side")
                                        .and_then(|v| v.as_str())
                                        .map(|s| s.eq_ignore_ascii_case("client"))
                                        .unwrap_or(false);
                                    if (mandatory || req_type) && !side_client {
                                        if let Some(dep_id) =
                                            d.get("modId").and_then(|v| v.as_str())
                                        {
                                            let lower = dep_id.to_ascii_lowercase();
                                            if !is_builtin_dep(&lower) {
                                                meta.required_deps.push(lower);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            break;
        }
    }

    // Check mixin configs and MCreator signals across ZIP entries
    let mut has_mcreator_pkg = false;
    let mut has_worldgen = false;
    let mut has_entity_or_be = false;
    let mut has_procedures = false;
    for i in 0..zip.len() {
        let Ok(mut entry) = zip.by_index(i) else {
            continue;
        };
        let n = entry.name().to_ascii_lowercase();
        if n.starts_with("net/mcreator/") || n.contains("mcreator") {
            has_mcreator_pkg = true;
        }
        if n.starts_with("data/") && n.contains("/worldgen/") {
            has_worldgen = true;
        }
        if n.ends_with(".class")
            && (n.contains("/entity/")
                || n.contains("/block_entity/")
                || n.contains("/blockentity/"))
        {
            has_entity_or_be = true;
        }
        if n.contains("/procedures/") || n.contains("/network/") {
            has_procedures = true;
        }
        if n.ends_with(".mixins.json") || n.ends_with("mixins.json") {
            let mut raw = String::new();
            if entry.read_to_string(&mut raw).is_ok() {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    let has_client = val
                        .get("client")
                        .and_then(|v| v.as_array())
                        .map(|a| !a.is_empty())
                        .unwrap_or(false);
                    let has_common = val
                        .get("mixins")
                        .and_then(|v| v.as_array())
                        .map(|a| !a.is_empty())
                        .unwrap_or(false);
                    let has_server = val
                        .get("server")
                        .and_then(|v| v.as_array())
                        .map(|a| !a.is_empty())
                        .unwrap_or(false);
                    if has_client && !has_common && !has_server {
                        meta.has_client_mixin_ref = true;
                    }
                }
            }
        }
    }

    if has_mcreator_pkg || meta_mentions_mcreator {
        meta.is_mcreator = true;
        if has_mcreator_pkg {
            meta.mcreator_signals.push("net/mcreator".to_string());
        }
        if meta_mentions_mcreator {
            meta.mcreator_signals.push("metadata".to_string());
        }
        if has_worldgen {
            meta.mcreator_signals.push("worldgen".to_string());
        }
        if has_entity_or_be {
            meta.mcreator_signals.push("entity/block_entity".to_string());
        }
        meta.mcreator_risk = Some(if has_worldgen || has_entity_or_be {
            "high".to_string()
        } else if has_procedures {
            "medium".to_string()
        } else {
            "low".to_string()
        });
    }

    meta
}

fn parse_mc_semver(mc: &str) -> (u32, u32, u32) {
    let mut parts = mc
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u32>().ok());
    (
        parts.next().unwrap_or(1),
        parts.next().unwrap_or(20),
        parts.next().unwrap_or(0),
    )
}

fn read_workspace_jvm_args(workspace_dir: &Path) -> Option<String> {
    for candidate in ["user_jvm_args.txt", "jvm_args.txt", "start.bat", "start.sh"] {
        let p = workspace_dir.join(candidate);
        if let Ok(raw) = fs::read_to_string(p) {
            if raw.contains("-Xmx") || raw.contains("-Xms") || raw.contains("-XX:") {
                return Some(raw);
            }
        }
    }
    None
}

fn parse_mem_mb(flag: &str) -> Option<u64> {
    let body = flag
        .strip_prefix("-Xmx")
        .or_else(|| flag.strip_prefix("-Xms"))?;
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }
    let last = trimmed.chars().last()?;
    let (num_str, mult) = match last.to_ascii_uppercase() {
        'G' => (&trimmed[..trimmed.len() - 1], 1024u64),
        'M' => (&trimmed[..trimmed.len() - 1], 1u64),
        'K' => return trimmed[..trimmed.len() - 1].parse::<u64>().ok().map(|k| k / 1024),
        _ => (trimmed, 1u64),
    };
    num_str.parse::<u64>().ok().map(|n| n * mult)
}

/// Version-aware Performance Mod Advisor & JVM/GC sanity rules.
pub fn advise_performance_mods(
    manifest: &PackManifest,
    installed_ids: &HashSet<String>,
    jvm_args: Option<&str>,
    out: &mut Vec<SuiteIssue>,
) {
    let mc = parse_mc_semver(&manifest.mc_version);
    let has = |candidates: &[&str]| {
        candidates
            .iter()
            .any(|c| installed_ids.contains(&c.to_ascii_lowercase()))
    };

    // 1. Redundant / obsolete optimization mods
    if mc >= (1, 20, 0) && has(&["starlight"]) {
        out.push(SuiteIssue {
            severity: "warning".to_string(),
            suite: "lint".to_string(),
            culprit_mod: Some("starlight".to_string()),
            file_path: Some("pack.toml".to_string()),
            line: None,
            message: format!(
                "Starlight is redundant on Minecraft {} (vanilla rewrote the lighting engine in 1.20).",
                manifest.mc_version
            ),
            suggested_fix: Some("Remove Starlight to reduce mod conflicts and startup overhead.".to_string()),
        });
    }
    if mc >= (1, 19, 4) && has(&["lazydfu"]) {
        out.push(SuiteIssue {
            severity: "warning".to_string(),
            suite: "lint".to_string(),
            culprit_mod: Some("lazydfu".to_string()),
            file_path: Some("pack.toml".to_string()),
            line: None,
            message: format!(
                "LazyDFU is obsolete on Minecraft {} (DFU initialization became lazy in vanilla 1.19.4).",
                manifest.mc_version
            ),
            suggested_fix: Some("Remove LazyDFU from this pack.".to_string()),
        });
    }

    // 2. Conflicting performance mod pairs
    let conflict_pairs: &[(&[&str], &[&str], &str)] = &[
        (
            &["sodium"],
            &["optifine", "optifabric"],
            "Sodium and OptiFine/OptiFabric are mutually incompatible renderers.",
        ),
        (
            &["embeddium"],
            &["rubidium", "optifine"],
            "Embeddium conflicts with Rubidium / OptiFine — keep Embeddium only.",
        ),
        (
            &["lithium"],
            &["canary", "radium"],
            "Lithium and Canary/Radium implement overlapping server tick mixins and conflict.",
        ),
    ];
    for (a, b, msg) in conflict_pairs {
        if has(a) && has(b) {
            out.push(SuiteIssue {
                severity: "error".to_string(),
                suite: "lint".to_string(),
                culprit_mod: Some(b[0].to_string()),
                file_path: Some("pack.toml".to_string()),
                line: None,
                message: (*msg).to_string(),
                suggested_fix: Some(format!("Remove `{}` and keep `{}`.", b[0], a[0])),
            });
        }
    }

    // 3. Missing baseline optimization recommendations for large packs (>100 mods)
    let mod_count = manifest.mods.len().max(installed_ids.len());
    if mod_count > 100 && !has(&["ferritecore", "modernfix", "entityculling", "entity-culling"]) {
        out.push(SuiteIssue {
            severity: "info".to_string(),
            suite: "lint".to_string(),
            culprit_mod: None,
            file_path: Some("pack.toml".to_string()),
            line: None,
            message: format!(
                "Large modpack ({mod_count} mods) has no baseline memory/tick optimizer installed."
            ),
            suggested_fix: Some(
                "Consider installing FerriteCore, ModernFix, and Entity Culling for lower RAM and faster chunk loading."
                    .to_string(),
            ),
        });
    }

    // 4. JVM / GC sanity checks
    if let Some(raw_jvm) = jvm_args {
        let mut xms_mb: Option<u64> = None;
        let mut xmx_mb: Option<u64> = None;
        let mut uses_g1 = false;
        let mut uses_zgc = false;
        for token in raw_jvm.split_whitespace() {
            if token.starts_with("-Xms") {
                xms_mb = parse_mem_mb(token);
            } else if token.starts_with("-Xmx") {
                xmx_mb = parse_mem_mb(token);
            } else if token.contains("UseG1GC") {
                uses_g1 = true;
            } else if token.contains("UseZGC") {
                uses_zgc = true;
            }
        }
        if let (Some(min_mb), Some(max_mb)) = (xms_mb, xmx_mb) {
            if min_mb != max_mb {
                out.push(SuiteIssue {
                    severity: "warning".to_string(),
                    suite: "lint".to_string(),
                    culprit_mod: None,
                    file_path: Some("user_jvm_args.txt".to_string()),
                    line: None,
                    message: format!(
                        "JVM heap mismatch: -Xms ({min_mb}M) != -Xmx ({max_mb}M) causes heap resize GC stutters."
                    ),
                    suggested_fix: Some(format!(
                        "Set -Xms{max_mb}M -Xmx{max_mb}M so heap size stays fixed."
                    )),
                });
            }
        }
        if let Some(max_mb) = xmx_mb {
            if max_mb > 12 * 1024 && (uses_g1 || !uses_zgc) {
                out.push(SuiteIssue {
                    severity: "warning".to_string(),
                    suite: "lint".to_string(),
                    culprit_mod: None,
                    file_path: Some("user_jvm_args.txt".to_string()),
                    line: None,
                    message: format!(
                        "Heap allocation ({max_mb}M > 12 GB) with G1GC risks long stop-the-world pauses."
                    ),
                    suggested_fix: Some(
                        "Switch to Generational ZGC on Java 21 (`-XX:+UseZGC -XX:+ZGenerational`) or keep heap at 8–10 GB."
                            .to_string(),
                    ),
                });
            }
        }
    }
}

fn is_builtin_dep(dep: &str) -> bool {
    matches!(
        dep,
        "minecraft"
            | "java"
            | "fabricloader"
            | "fabric-loader"
            | "fabric"
            | "fabric-api"
            | "quilt_loader"
            | "forge"
            | "neoforge"
    )
}

fn validate_dir_syntax(root: &Path, dir: &Path, out: &mut Vec<SuiteIssue>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            validate_dir_syntax(root, &path, out);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "json" | "json5" | "toml" | "snbt") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");

        match ext.as_str() {
            "toml" => {
                if let Err(err) = toml::from_str::<toml::Value>(&raw) {
                    out.push(SuiteIssue {
                        severity: "error".to_string(),
                        suite: "lint".to_string(),
                        culprit_mod: None,
                        file_path: Some(rel),
                        line: None,
                        message: format!("TOML syntax error: {err}"),
                        suggested_fix: Some("Open file in CodeMirror Inspector and fix TOML syntax.".to_string()),
                    });
                }
            }
            "json" | "json5" => {
                let cleaned = strip_json5_comments(&raw);
                if let Err(err) = serde_json::from_str::<serde_json::Value>(&cleaned) {
                    out.push(SuiteIssue {
                        severity: "error".to_string(),
                        suite: "lint".to_string(),
                        culprit_mod: None,
                        file_path: Some(rel),
                        line: Some(err.line()),
                        message: format!("JSON/JSON5 syntax error at line {}: {err}", err.line()),
                        suggested_fix: Some("Fix missing comma, quote, or bracket in JSON/JSON5.".to_string()),
                    });
                }
            }
            "snbt" => {
                if let Some((line, msg)) = validate_snbt_brackets(&raw) {
                    out.push(SuiteIssue {
                        severity: "error".to_string(),
                        suite: "lint".to_string(),
                        culprit_mod: None,
                        file_path: Some(rel),
                        line: Some(line),
                        message: msg,
                        suggested_fix: Some("Check matching braces/brackets in SNBT file.".to_string()),
                    });
                }
            }
            _ => {}
        }
    }
}

fn validate_snbt_brackets(raw: &str) -> Option<(usize, String)> {
    let mut stack: Vec<(char, usize)> = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let mut in_str = false;
        let mut quote = '"';
        let mut esc = false;
        for ch in line.chars() {
            if in_str {
                if esc {
                    esc = false;
                } else if ch == '\\' {
                    esc = true;
                } else if ch == quote {
                    in_str = false;
                }
                continue;
            }
            if ch == '#' {
                break;
            }
            if ch == '"' || ch == '\'' {
                in_str = true;
                quote = ch;
            } else if ch == '{' || ch == '[' {
                stack.push((ch, idx + 1));
            } else if ch == '}' || ch == ']' {
                let expected = if ch == '}' { '{' } else { '[' };
                match stack.pop() {
                    Some((open, _)) if open == expected => {}
                    _ => {
                        return Some((idx + 1, format!("SNBT syntax error: unmatched closing `{ch}`")));
                    }
                }
            }
        }
        if in_str {
            return Some((idx + 1, "SNBT syntax error: unterminated string literal".to_string()));
        }
    }
    stack
        .first()
        .map(|(ch, ln)| (*ln, format!("SNBT syntax error: unclosed `{ch}`")))
}

fn expected_datapack_format(mc_version: &str) -> Option<u64> {
    if mc_version.starts_with("1.21.4") {
        Some(61)
    } else if mc_version.starts_with("1.21") {
        Some(48)
    } else if mc_version.starts_with("1.20.5") || mc_version.starts_with("1.20.6") {
        Some(41)
    } else if mc_version.starts_with("1.20.1") || mc_version.starts_with("1.20.2") {
        Some(15)
    } else if mc_version.starts_with("1.19.2") {
        Some(10)
    } else {
        None
    }
}

fn check_pack_mcmeta(
    root: &Path,
    path: &Path,
    raw: &str,
    mc_version: &str,
    expected: Option<u64>,
    out: &mut Vec<SuiteIssue>,
) {
    let rel = path
        .strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/");
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        out.push(SuiteIssue {
            severity: "error".to_string(),
            suite: "lint".to_string(),
            culprit_mod: None,
            file_path: Some(rel),
            line: None,
            message: "Invalid JSON in pack.mcmeta".to_string(),
            suggested_fix: Some("Repair JSON syntax in pack.mcmeta.".to_string()),
        });
        return;
    };
    if let (Some(exp), Some(actual)) = (expected, val.pointer("/pack/pack_format").and_then(|v| v.as_u64())) {
        if actual != exp {
            out.push(SuiteIssue {
                severity: "warning".to_string(),
                suite: "lint".to_string(),
                culprit_mod: None,
                file_path: Some(rel),
                line: None,
                message: format!(
                    "Datapack `pack_format` is {actual}, expected {exp} for MC {mc_version}."
                ),
                suggested_fix: Some(format!("Update `pack.pack_format` to {exp}.")),
            });
        }
    }
}

// ============================================================================
// Suite B: Script, Recipe & Loot Integrity Audit
// ============================================================================

/// Writes the KubeJS runtime test harness script (`kubejs/server_scripts/__studio_test_harness.js`).
pub fn write_kubejs_test_harness(workspace_dir: &Path) -> Result<String> {
    let rel = "kubejs/server_scripts/__studio_test_harness.js";
    let target = workspace_dir.join(rel);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let script = r#"// Generated by Modpack Studio — Suite B Headless Script & Recipe Integrity Harness
ServerEvents.loaded(event => {
  try {
    const marker = JsonIO.read('.studio/dumps/run_diagnostics_marker.json');
    if (!marker || !marker.run) return;
    const report = { empty_tag_recipes: [], runtime_errors: [] };
    JsonIO.write('.studio/dumps/diagnostics_report.json', report);
    console.info('[MODPACK_STUDIO_DIAG_COMPLETE]');
    if (event.server && typeof event.server.stop === 'function') {
      event.server.stop();
    }
  } catch (e) {}
});
"#;
    fs::write(&target, script)?;
    Ok(rel.to_string())
}

fn run_suite_b_scripts_and_recipes(workspace_dir: &Path, out: &mut Vec<SuiteIssue>) {
    // 1. Scrape KubeJS logs (`logs/kubejs/startup.log`, `server.log`, `client.log`)
    for log_name in ["startup.log", "server.log", "client.log"] {
        let log_path = workspace_dir.join("logs").join("kubejs").join(log_name);
        if let Ok(raw) = fs::read_to_string(&log_path) {
            for line in raw.lines() {
                if line.contains("Error") || line.contains("Exception") || line.contains("minecraft:air") {
                    let (script_file, script_line) = extract_kubejs_location(line);
                    out.push(SuiteIssue {
                        severity: if line.contains("minecraft:air") {
                            "warning".to_string()
                        } else {
                            "error".to_string()
                        },
                        suite: "scripts".to_string(),
                        culprit_mod: Some("kubejs".to_string()),
                        file_path: script_file.or_else(|| Some(format!("logs/kubejs/{log_name}"))),
                        line: script_line,
                        message: line.trim().to_string(),
                        suggested_fix: Some("Fix KubeJS script syntax or invalid item/tag ID.".to_string()),
                    });
                }
            }
        }
    }

    // 2. Scan crafting/smelting recipes across mods/*.jar, datapacks/, and kubejs/data/ for identical input collisions
    // Map: normalized_input_signature -> Vec<(recipe_id, output_item, source_mod, file_path)>
    let mut recipe_sigs: BTreeMap<String, Vec<(String, String, String, String)>> = BTreeMap::new();

    // Scan mods/*.jar
    let mods_dir = workspace_dir.join("mods");
    if let Ok(entries) = fs::read_dir(&mods_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            let fname = entry.file_name().to_string_lossy().to_string();
            if p.is_file() && fname.ends_with(".jar") {
                scan_zip_recipes(&p, &fname, &mut recipe_sigs, out);
            }
        }
    }

    // Scan datapacks/ and kubejs/data/
    for folder in ["datapacks", "kubejs/data"] {
        let dir = workspace_dir.join(folder);
        if dir.is_dir() {
            scan_dir_recipes(workspace_dir, &dir, &mut recipe_sigs, out);
        }
    }

    for (_sig, list) in recipe_sigs {
        if list.len() < 2 {
            continue;
        }
        let distinct_outputs: HashSet<&str> = list.iter().map(|(_, o, _, _)| o.as_str()).collect();
        if distinct_outputs.len() > 1 {
            let summary = list
                .iter()
                .map(|(rid, out_id, mod_id, _)| format!("{rid} ({mod_id} -> {out_id})"))
                .collect::<Vec<_>>()
                .join(" vs ");
            let first = &list[0];
            out.push(SuiteIssue {
                severity: "warning".to_string(),
                suite: "scripts".to_string(),
                culprit_mod: Some(first.2.clone()),
                file_path: Some(first.3.clone()),
                line: None,
                message: format!("Duplicate crafting recipe collision: {summary}"),
                suggested_fix: Some(
                    "Resolve with Polymorph or override/remove one recipe in KubeJS `ServerEvents.recipes`."
                        .to_string(),
                ),
            });
        }
    }
}

fn scan_zip_recipes(
    jar_path: &Path,
    jar_name: &str,
    sigs: &mut BTreeMap<String, Vec<(String, String, String, String)>>,
    out: &mut Vec<SuiteIssue>,
) {
    let Ok(f) = fs::File::open(jar_path) else {
        return;
    };
    let Ok(mut zip) = ZipArchive::new(f) else {
        return;
    };
    for i in 0..zip.len() {
        let Ok(mut entry) = zip.by_index(i) else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        if let Some((ns, recipe_path)) = parse_recipe_path(&name) {
            let mut raw = String::new();
            if entry.read_to_string(&mut raw).is_ok() {
                if let Some((sig, output)) = extract_recipe_signature(&raw) {
                    let recipe_id = format!("{ns}:{recipe_path}");
                    sigs.entry(sig).or_default().push((
                        recipe_id,
                        output,
                        ns.to_string(),
                        format!("mods/{jar_name}!/{name}"),
                    ));
                }
            }
        } else if (name.contains("/loot_table/") || name.contains("/loot_tables/"))
            && name.ends_with(".json")
        {
            let mut raw = String::new();
            if entry.read_to_string(&mut raw).is_ok() {
                if let Err(err) = serde_json::from_str::<serde_json::Value>(&raw) {
                    out.push(SuiteIssue {
                        severity: "error".to_string(),
                        suite: "scripts".to_string(),
                        culprit_mod: Some(jar_name.to_string()),
                        file_path: Some(format!("mods/{jar_name}!/{name}")),
                        line: Some(err.line()),
                        message: format!("Invalid loot table JSON: {err}"),
                        suggested_fix: Some("Fix loot table JSON or override via datapack.".to_string()),
                    });
                }
            }
        }
    }
}

fn scan_dir_recipes(
    root: &Path,
    dir: &Path,
    sigs: &mut BTreeMap<String, Vec<(String, String, String, String)>>,
    out: &mut Vec<SuiteIssue>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            scan_dir_recipes(root, &p, sigs, out);
            continue;
        }
        let rel = p
            .strip_prefix(root)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        if let Some((ns, recipe_path)) = parse_recipe_path(&rel) {
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Some((sig, output)) = extract_recipe_signature(&raw) {
                    let recipe_id = format!("{ns}:{recipe_path}");
                    sigs.entry(sig).or_default().push((
                        recipe_id,
                        output,
                        ns.to_string(),
                        rel,
                    ));
                }
            }
        } else if (rel.contains("/loot_table/") || rel.contains("/loot_tables/")) && rel.ends_with(".json") {
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Err(err) = serde_json::from_str::<serde_json::Value>(&raw) {
                    out.push(SuiteIssue {
                        severity: "error".to_string(),
                        suite: "scripts".to_string(),
                        culprit_mod: None,
                        file_path: Some(rel),
                        line: Some(err.line()),
                        message: format!("Invalid loot table JSON: {err}"),
                        suggested_fix: Some("Repair loot table JSON syntax.".to_string()),
                    });
                }
            }
        }
    }
}

fn parse_recipe_path(path: &str) -> Option<(&str, &str)> {
    if !path.ends_with(".json") {
        return None;
    }
    let idx = path.find("data/")?;
    let rest = &path[idx + 5..];
    let (ns, after_ns) = rest.split_once('/')?;
    let sub = after_ns
        .strip_prefix("recipe/")
        .or_else(|| after_ns.strip_prefix("recipes/"))?;
    Some((ns, sub.trim_end_matches(".json")))
}

fn extract_recipe_signature(raw: &str) -> Option<(String, String)> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let rtype = val.get("type").and_then(|v| v.as_str())?;
    let output = val
        .pointer("/result/id")
        .or_else(|| val.pointer("/result/item"))
        .or_else(|| val.get("result"))
        .and_then(|v| v.as_str())?
        .to_string();

    if rtype.ends_with("crafting_shaped") {
        let pattern = val.get("pattern")?.as_array()?;
        let key_obj = val.get("key")?.as_object()?;
        let mut rows = Vec::new();
        for row in pattern {
            let mut expanded = Vec::new();
            for ch in row.as_str()?.chars() {
                if ch == ' ' {
                    expanded.push("_".to_string());
                } else if let Some(ing) = key_obj.get(&ch.to_string()) {
                    expanded.push(normalize_ingredient(ing));
                } else {
                    expanded.push(ch.to_string());
                }
            }
            rows.push(expanded.join(","));
        }
        return Some((format!("shaped:{}", rows.join("|")), output));
    }

    if rtype.ends_with("crafting_shapeless") {
        let ings = val.get("ingredients")?.as_array()?;
        let mut items: Vec<String> = ings.iter().map(normalize_ingredient).collect();
        items.sort();
        return Some((format!("shapeless:{}", items.join("+")), output));
    }

    if rtype.ends_with("smelting") || rtype.ends_with("blasting") {
        let ing = val.get("ingredient")?;
        return Some((format!("{rtype}:{}", normalize_ingredient(ing)), output));
    }

    None
}

fn normalize_ingredient(v: &serde_json::Value) -> String {
    if let Some(s) = v.as_str() {
        return s.to_string();
    }
    if let Some(item) = v.get("item").and_then(|x| x.as_str()) {
        return item.to_string();
    }
    if let Some(tag) = v.get("tag").and_then(|x| x.as_str()) {
        return format!("#{tag}");
    }
    v.to_string()
}

fn extract_kubejs_location(line: &str) -> (Option<String>, Option<usize>) {
    for tok in line.split_whitespace() {
        let clean = tok.trim_matches(|c| matches!(c, '(' | ')' | '[' | ']' | ',' | ';'));
        if let Some((file, rest)) = clean.split_once(".js:") {
            let line_num = rest
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .and_then(|d| d.parse::<usize>().ok());
            return (Some(format!("{file}.js")), line_num);
        }
    }
    (None, None)
}

// ============================================================================
// Suite C: Worldgen & Tick-Lag Stress Analysis (MSPT)
// ============================================================================

fn run_suite_c_stress_analysis(
    workspace_dir: &Path,
    mspt_threshold: f64,
    out: &mut Vec<SuiteIssue>,
) -> (Option<f64>, Option<f64>) {
    let mut tick_samples: Vec<f64> = Vec::new();

    // 1. Check `.studio/dumps/mspt_profile.json` if present
    let prof_path = workspace_dir
        .join(".studio")
        .join("dumps")
        .join("mspt_profile.json");
    if let Ok(raw) = fs::read_to_string(&prof_path) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(arr) = val.get("tick_ms").and_then(|v| v.as_array()) {
                for v in arr {
                    if let Some(ms) = v.as_f64() {
                        tick_samples.push(ms);
                    }
                }
            }
        }
    }

    // 2. Scan `logs/latest.log` for overload warnings ("Running Xms or Y ticks behind")
    let latest_log = workspace_dir.join("logs").join("latest.log");
    if let Ok(raw) = fs::read_to_string(&latest_log) {
        for (idx, line) in raw.lines().enumerate() {
            if line.contains("Can't keep up!") && line.contains("ms or") {
                if let Some(ms) = extract_running_ms(line) {
                    tick_samples.push(ms);
                    if ms > mspt_threshold * 10.0 {
                        out.push(SuiteIssue {
                            severity: "warning".to_string(),
                            suite: "stress".to_string(),
                            culprit_mod: None,
                            file_path: Some("logs/latest.log".to_string()),
                            line: Some(idx + 1),
                            message: format!(
                                "Server tick lag spike detected: {ms:.0}ms behind (threshold {mspt_threshold:.1}ms/tick)."
                            ),
                            suggested_fix: Some(
                                "Run `studio bisect --oracle mspt --max-mspt 45` or profile with Spark."
                                    .to_string(),
                            ),
                        });
                    }
                }
            }
        }
    }

    if tick_samples.is_empty() {
        return (None, None);
    }

    let avg = tick_samples.iter().sum::<f64>() / tick_samples.len() as f64;
    tick_samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p95_idx = ((tick_samples.len() as f64 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(tick_samples.len() - 1);
    let p95 = tick_samples[p95_idx];

    if avg > mspt_threshold {
        out.push(SuiteIssue {
            severity: "error".to_string(),
            suite: "stress".to_string(),
            culprit_mod: None,
            file_path: None,
            line: None,
            message: format!(
                "Average MSPT ({avg:.1}ms, p95 {p95:.1}ms) exceeds target threshold ({mspt_threshold:.1}ms)."
            ),
            suggested_fix: Some("Investigate worldgen/entity-ticking mods or run MSPT bisect.".to_string()),
        });
    }

    (Some((avg * 10.0).round() / 10.0), Some((p95 * 10.0).round() / 10.0))
}

fn extract_running_ms(line: &str) -> Option<f64> {
    let idx = line.find("Running ")?;
    let rest = &line[idx + 8..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<f64>().ok()
}

// ============================================================================
// Phase 3: GC Log Analyzer + Spark Profiler & Chunk-Gen Stress Suite
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GcLogSummary {
    pub peak_heap_mb: f64,
    pub xmx_mb: f64,
    pub peak_heap_pct: f64,
    pub pause_count: usize,
    pub max_pause_ms: f64,
    pub total_pause_ms: f64,
    pub stw_pause_pct: f64,
    pub leak_suspected: bool,
    pub post_gc_baseline_mb: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LagCulpritEntry {
    pub mod_slug: String,
    pub mod_name: String,
    pub sample_pct: f64,
    pub est_mspt: f64,
    pub hot_class: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SparkStressReport {
    pub avg_mspt: Option<f64>,
    pub p95_mspt: Option<f64>,
    pub gc: Option<GcLogSummary>,
    pub top_culprits: Vec<LagCulpritEntry>,
    pub spark_summary: String,
    pub ran_live_stress: bool,
}

/// Parse Java 17/21 `-Xlog:gc*` or Java 8 `-XX:+PrintGCDetails` logs into heap/pause metrics
/// and a monotonic post-GC baseline memory leak heuristic.
pub fn parse_gc_log(raw: &str, default_xmx_mb: f64) -> GcLogSummary {
    let mut peak_heap_mb = 0.0f64;
    let mut xmx_mb = default_xmx_mb;
    let mut pause_count = 0usize;
    let mut max_pause_ms = 0.0f64;
    let mut total_pause_ms = 0.0f64;
    let mut post_gc_baseline_mb: Vec<f64> = Vec::new();
    let mut max_uptime_secs = 0.0f64;

    for line in raw.lines() {
        // Track uptime `[12.345s]`
        if let Some(pos) = line.find("s]") {
            let prefix = &line[..pos];
            if let Some(start) = prefix.rfind('[') {
                if let Ok(u) = prefix[start + 1..].trim().parse::<f64>() {
                    if u > max_uptime_secs {
                        max_uptime_secs = u;
                    }
                }
            }
        }

        // Parse `1200M->450M(4096M)` or `120000K->45000K(4194304K)` heap transitions
        if let Some(arrow) = line.find("->") {
            let before_str: String = line[..arrow]
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit() || *c == 'M' || *c == 'K' || *c == 'G')
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            let after_rest = &line[arrow + 2..];
            let after_str: String = after_rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == 'M' || *c == 'K' || *c == 'G')
                .collect();

            if let Some(before_mb) = parse_gc_size_mb(&before_str) {
                if before_mb > peak_heap_mb {
                    peak_heap_mb = before_mb;
                }
            }
            if let Some(after_mb) = parse_gc_size_mb(&after_str) {
                post_gc_baseline_mb.push((after_mb * 10.0).round() / 10.0);
                if after_mb > peak_heap_mb {
                    peak_heap_mb = after_mb;
                }
            }
            if let Some(paren_start) = after_rest.find('(') {
                if let Some(paren_end) = after_rest[paren_start + 1..].find(')') {
                    let cap_str = &after_rest[paren_start + 1..paren_start + 1 + paren_end];
                    if let Some(cap_mb) = parse_gc_size_mb(cap_str) {
                        if cap_mb > xmx_mb {
                            xmx_mb = cap_mb;
                        }
                    }
                }
            }
        }

        // Parse pause durations (`24.512ms` or `0.025 secs`)
        let is_pause_line =
            line.contains("Pause ") || line.contains("[GC") || line.contains("[Full GC");
        if is_pause_line {
            if let Some(ms) = extract_gc_pause_ms(line) {
                pause_count += 1;
                total_pause_ms += ms;
                if ms > max_pause_ms {
                    max_pause_ms = ms;
                }
            }
        }
    }

    // Memory leak heuristic: >= 4 post-GC samples with strictly rising trend and >25% net baseline growth
    let leak_suspected = if post_gc_baseline_mb.len() >= 4 {
        let first = post_gc_baseline_mb[0];
        let last = *post_gc_baseline_mb.last().unwrap_or(&first);
        let rising_steps = post_gc_baseline_mb
            .windows(2)
            .filter(|w| w[1] > w[0])
            .count();
        rising_steps >= post_gc_baseline_mb.len() - 2 && first > 0.0 && last >= first * 1.25
    } else {
        false
    };

    let peak_heap_pct = if xmx_mb > 0.0 {
        ((peak_heap_mb / xmx_mb) * 1000.0).round() / 10.0
    } else {
        0.0
    };
    let stw_pause_pct = if max_uptime_secs > 0.1 {
        (((total_pause_ms / 1000.0) / max_uptime_secs) * 1000.0).round() / 10.0
    } else {
        0.0
    };

    GcLogSummary {
        peak_heap_mb: (peak_heap_mb * 10.0).round() / 10.0,
        xmx_mb: (xmx_mb * 10.0).round() / 10.0,
        peak_heap_pct,
        pause_count,
        max_pause_ms: (max_pause_ms * 10.0).round() / 10.0,
        total_pause_ms: (total_pause_ms * 10.0).round() / 10.0,
        stw_pause_pct,
        leak_suspected,
        post_gc_baseline_mb,
    }
}

fn parse_gc_size_mb(token: &str) -> Option<f64> {
    let t = token.trim();
    if t.len() < 2 {
        return None;
    }
    let unit = t.chars().last()?.to_ascii_uppercase();
    let num: f64 = t[..t.len() - 1].parse().ok()?;
    match unit {
        'G' => Some(num * 1024.0),
        'M' => Some(num),
        'K' => Some(num / 1024.0),
        _ => None,
    }
}

fn extract_gc_pause_ms(line: &str) -> Option<f64> {
    // Unified GC log ends with ` 14.321ms`
    for tok in line.split_whitespace().rev() {
        if let Some(num) = tok.strip_suffix("ms") {
            if let Ok(v) = num.parse::<f64>() {
                return Some(v);
            }
        }
    }
    // Java 8 style `0.0451234 secs`
    let parts: Vec<&str> = line.split_whitespace().collect();
    for w in parts.windows(2) {
        if w[1].starts_with("secs") {
            if let Ok(s) = w[0].parse::<f64>() {
                return Some(s * 1000.0);
            }
        }
    }
    None
}

/// Map hot Java class/package samples from Spark text/JSON output through `cache_db::mod_packages`
/// to rank the Top 10 laggiest mods.
pub fn rank_spark_culprits(
    raw_spark: &str,
    avg_mspt: f64,
    cache: Option<&CacheIndex>,
) -> Vec<LagCulpritEntry> {
    let mut by_mod: HashMap<String, (String, f64, String)> = HashMap::new();

    for line in raw_spark.lines() {
        // Match lines containing a percentage like `18.4%` and a Java dotted class name like `com.simibubi.create.Foo`
        let pct = line.split_whitespace().find_map(|tok| {
            let clean = tok.trim_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != '%');
            clean.strip_suffix('%').and_then(|n| n.parse::<f64>().ok())
        });
        let Some(sample_pct) = pct else {
            continue;
        };
        let hot_class = line.split_whitespace().find(|tok| {
            tok.contains('.')
                && tok.chars().next().is_some_and(|c| c.is_ascii_lowercase())
                && !tok.starts_with("java.")
                && !tok.starts_with("net.minecraft.")
                && !tok.starts_with("sun.")
        });
        let Some(class_tok) = hot_class else {
            continue;
        };
        let clean_class = class_tok
            .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '_' && c != '$')
            .to_string();
        if clean_class.is_empty() {
            continue;
        }

        let (slug, name) = cache
            .and_then(|c| c.resolve_class_to_mod(&clean_class))
            .map(|m| (m.mod_slug, m.mod_name))
            .unwrap_or_else(|| {
                let fallback = clean_class
                    .split('.')
                    .nth(1)
                    .or_else(|| clean_class.split('.').next())
                    .unwrap_or("unknown")
                    .to_string();
                (fallback.clone(), fallback)
            });

        let entry = by_mod
            .entry(slug)
            .or_insert_with(|| (name, 0.0, clean_class.clone()));
        entry.1 += sample_pct;
    }

    let mut ranked: Vec<LagCulpritEntry> = by_mod
        .into_iter()
        .map(|(slug, (mod_name, pct, hot_class))| {
            let clamped_pct = (pct.min(100.0) * 10.0).round() / 10.0;
            let est_mspt = ((avg_mspt * (clamped_pct / 100.0)) * 10.0).round() / 10.0;
            LagCulpritEntry {
                mod_slug: slug,
                mod_name,
                sample_pct: clamped_pct,
                est_mspt,
                hot_class,
            }
        })
        .collect();
    ranked.sort_by(|a, b| {
        b.sample_pct
            .partial_cmp(&a.sample_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    ranked.truncate(10);
    ranked
}

/// Analyze any existing `gc.log`, `logs/latest.log`, and Spark summary files in `workspace_dir`.
pub fn analyze_existing_spark_and_gc(workspace_dir: &Path) -> SparkStressReport {
    let mut dummy_issues = Vec::new();
    let (avg_mspt, p95_mspt) = run_suite_c_stress_analysis(workspace_dir, 50.0, &mut dummy_issues);

    let gc = [
        workspace_dir.join("gc.log"),
        workspace_dir.join("logs/gc.log"),
        workspace_dir.join(".studio/dumps/gc.log"),
    ]
    .into_iter()
    .find_map(|p| fs::read_to_string(p).ok())
    .map(|raw| parse_gc_log(&raw, 4096.0));

    let spark_text = [
        workspace_dir.join(".studio/dumps/spark_summary.txt"),
        workspace_dir.join("logs/latest.log"),
    ]
    .into_iter()
    .find_map(|p| fs::read_to_string(p).ok())
    .unwrap_or_default();

    let cache = CacheIndex::open_default();
    let top_culprits =
        rank_spark_culprits(&spark_text, avg_mspt.unwrap_or(50.0), cache.as_ref());

    SparkStressReport {
        avg_mspt,
        p95_mspt,
        gc,
        top_culprits,
        spark_summary: if spark_text.is_empty() {
            "No existing Spark/GC profile found. Run the live Spark + GC Stress Suite to profile."
                .to_string()
        } else {
            "Analyzed existing workspace logs & GC profile.".to_string()
        },
        ran_live_stress: false,
    }
}

/// Run the scripted isolated headless Spark + GC + Chunk-Gen stress suite over localhost RCON.
pub async fn run_spark_gc_stress_suite(
    workspace_dir: &Path,
    preferred_java: Option<&str>,
    duration_secs: u64,
    chunk_radius: i32,
    entity_count: usize,
) -> Result<SparkStressReport> {
    let manifest = PackManifest::load(workspace_dir)?;
    let java_bin = ensure_java_for_mc(&manifest.mc_version, preferred_java).await?;
    let prepared = ensure_managed_server(&manifest.mc_version, manifest.loader, &java_bin).await?;

    // Stage user mods + isolated Spark into runner (ZERO pollution of user's `mods/`)
    let _ = stage_workspace_into_runner(workspace_dir, &prepared.runner_dir)?;
    let runner_mods = prepared.runner_dir.join("mods");
    let _ = ensure_spark_in_runner_mods(&runner_mods, &manifest.mc_version, manifest.loader).await;

    // Bind ephemeral localhost-only RCON port & random per-session password
    let rcon_port = find_ephemeral_localhost_port()?;
    let rcon_pass = generate_session_rcon_password();
    write_stress_server_properties(&prepared.runner_dir, rcon_port, &rcon_pass)?;

    // Build launch args with GC logging
    let java_major = recommended_java_major(&manifest.mc_version);
    let mut launch_args = gc_logging_jvm_args(java_major);
    launch_args.extend(prepared.launch_args.clone());

    let runner_dir = prepared.runner_dir.clone();
    let java_owned = prepared.java_bin.clone();
    let radius = chunk_radius.clamp(16, 256);
    let dur = duration_secs.clamp(15, 180);

    let mut cmd = Command::new(&java_owned);
    cmd.args(&launch_args)
        .current_dir(&runner_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd.spawn()?;
    let stdout = child.stdout.take();

    // Wait up to 90s for server boot (`Done (`) on background thread
    let booted = tokio::task::spawn_blocking(move || {
        let start = Instant::now();
        if let Some(out) = stdout {
            let reader = BufReader::new(out);
            for line in reader.lines().map_while(std::result::Result::ok) {
                if line.contains("Done (") && line.contains("For help, type") {
                    return true;
                }
                if start.elapsed() > Duration::from_secs(90) {
                    return false;
                }
            }
        }
        false
    })
    .await
    .unwrap_or(false);

    let mut spark_output = String::new();
    if booted {
        // Connect strictly to 127.0.0.1 and execute stress scenario
        if let Ok(mut rcon) = RconClient::connect_localhost(rcon_port, &rcon_pass).await {
            let _ = rcon
                .send_command(&format!("spark profiler start --timeout {dur}"))
                .await;
            let _ = rcon
                .send_command(&format!(
                    "forceload add -{radius} -{radius} {radius} {radius}"
                ))
                .await;
            for _ in 0..entity_count.min(30) {
                let _ = rcon.send_command("summon minecraft:zombie 0 80 0").await;
            }
            tokio::time::sleep(Duration::from_secs(dur.min(45))).await;
            if let Ok(tps) = rcon.send_command("spark tps").await {
                spark_output.push_str(&tps);
                spark_output.push('\n');
            }
            if let Ok(stop_out) = rcon.send_command("spark profiler stop").await {
                spark_output.push_str(&stop_out);
                spark_output.push('\n');
            }
            let _ = rcon.send_command("stop").await;
        }
    }

    let _ = child.kill();
    let _ = child.wait();

    // Persist summary artifacts into `.studio/dumps/`
    let dumps_dir = workspace_dir.join(".studio").join("dumps");
    let _ = fs::create_dir_all(&dumps_dir);
    let gc = fs::read_to_string(runner_dir.join("gc.log"))
        .ok()
        .map(|raw| {
            let _ = fs::write(dumps_dir.join("gc.log"), &raw);
            parse_gc_log(&raw, 4096.0)
        });
    if !spark_output.trim().is_empty() {
        let _ = fs::write(dumps_dir.join("spark_summary.txt"), &spark_output);
    }

    let mut dummy_issues = Vec::new();
    let (avg_mspt, p95_mspt) = run_suite_c_stress_analysis(&runner_dir, 50.0, &mut dummy_issues);
    let cache = CacheIndex::open_default();
    let top_culprits =
        rank_spark_culprits(&spark_output, avg_mspt.unwrap_or(50.0), cache.as_ref());

    let _ = cleanup_runner_temp_files(&runner_dir);

    Ok(SparkStressReport {
        avg_mspt,
        p95_mspt,
        gc,
        top_culprits,
        spark_summary: if booted {
            if spark_output.trim().is_empty() {
                "Stress scenario completed cleanly via localhost RCON.".to_string()
            } else {
                spark_output.trim().to_string()
            }
        } else {
            "Headless server did not finish booting within 90s; check Tier-1 Crash Forensics."
                .to_string()
        },
        ran_live_stress: true,
    })
}

// ============================================================================
// Suite E: Multiplayer & Server-Sync Parity Check
// ============================================================================

fn run_suite_e_parity(workspace_dir: &Path, out: &mut Vec<SuiteIssue>) {
    let Ok(manifest) = PackManifest::load(workspace_dir) else {
        return;
    };
    let Ok(lock) = PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)
    else {
        return;
    };

    // Flag client-only-looking slugs marked as `server` or `both`
    const KNOWN_CLIENT_ONLY_SLUGS: &[&str] = &[
        "iris",
        "oculus",
        "sodium",
        "rubidium",
        "embeddium",
        "optifine",
        "fancymenu",
        "drippyloadingscreen",
        "sound-physics-remastered",
        "ambient-sounds",
        "immediatelyfast",
        "entityculling",
        "modmenu",
    ];

    for m in &lock.locked_mods {
        if !m.enabled {
            continue;
        }
        let slug_lower = m.slug.to_ascii_lowercase();
        if m.side != Side::Client
            && KNOWN_CLIENT_ONLY_SLUGS
                .iter()
                .any(|c| slug_lower == *c || slug_lower.contains(c))
        {
            out.push(SuiteIssue {
                severity: "warning".to_string(),
                suite: "parity".to_string(),
                culprit_mod: Some(m.slug.clone()),
                file_path: Some(format!("mods/{}.pw.toml", m.slug)),
                line: None,
                message: format!(
                    "Known client-only mod `{}` is tagged side=`{}` and will be shipped to dedicated servers.",
                    m.name, m.side
                ),
                suggested_fix: Some(format!("Change `{}` side to `client`.", m.slug)),
            });
        }
    }

    // Check `kubejs/startup_scripts` exists if `kubejs/server_scripts` defines custom items/blocks
    let server_scripts = workspace_dir.join("kubejs/server_scripts");
    let client_scripts = workspace_dir.join("kubejs/client_scripts");
    if client_scripts.is_dir() && !server_scripts.is_dir() {
        out.push(SuiteIssue {
            severity: "info".to_string(),
            suite: "parity".to_string(),
            culprit_mod: Some("kubejs".to_string()),
            file_path: Some("kubejs/client_scripts".to_string()),
            line: None,
            message: "Workspace has `kubejs/client_scripts/` without `kubejs/server_scripts/`; verify recipe/tag sync on multiplayer servers.".to_string(),
            suggested_fix: None,
        });
    }
}

fn strip_json5_comments(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_str = false;
    let mut esc = false;
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_str {
            out.push(c);
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
            out.push(c);
            i += 1;
        } else if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else {
            out.push(c);
            i += 1;
        }
    }
    // Strip trailing commas
    let mut clean = String::with_capacity(out.len());
    let oc: Vec<char> = out.chars().collect();
    let mut j = 0;
    in_str = false;
    esc = false;
    while j < oc.len() {
        let c = oc[j];
        if in_str {
            clean.push(c);
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            j += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
            clean.push(c);
            j += 1;
        } else if c == ',' {
            let mut k = j + 1;
            while k < oc.len() && oc[k].is_whitespace() {
                k += 1;
            }
            if k < oc.len() && (oc[k] == '}' || oc[k] == ']') {
                j += 1;
            } else {
                clean.push(c);
                j += 1;
            }
        } else {
            clean.push(c);
            j += 1;
        }
    }
    clean
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::init_pack;
    use crate::model::ModLoader;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;

    #[test]
    fn suites_detect_duplicate_crafting_recipe_broken_snbt_and_client_leak() {
        let dir = tempdir().unwrap();
        init_pack(dir.path(), "DiagTest", "1.21.1", ModLoader::Fabric).unwrap();
        let mods = dir.path().join("mods");
        fs::create_dir_all(&mods).unwrap();

        // Mod A: client-only mod + shaped crafting recipe for oak planks -> stick_a
        {
            let f = fs::File::create(mods.join("mod_a.jar")).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            z.start_file("fabric.mod.json", opts).unwrap();
            z.write_all(br#"{"id":"mod_a","environment":"client"}"#)
                .unwrap();
            z.start_file("data/mod_a/recipe/custom_stick.json", opts)
                .unwrap();
            z.write_all(
                br#"{"type":"minecraft:crafting_shaped","pattern":["A","A"],"key":{"A":{"item":"minecraft:oak_planks"}},"result":{"id":"mod_a:stick_a"}}"#,
            )
            .unwrap();
            z.finish().unwrap();
        }

        // Mod B: identical shaped crafting recipe producing a different output!
        {
            let f = fs::File::create(mods.join("mod_b.jar")).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            z.start_file("fabric.mod.json", opts).unwrap();
            z.write_all(br#"{"id":"mod_b"}"#).unwrap();
            z.start_file("data/mod_b/recipe/other_stick.json", opts)
                .unwrap();
            z.write_all(
                br#"{"type":"minecraft:crafting_shaped","pattern":["A","A"],"key":{"A":{"item":"minecraft:oak_planks"}},"result":{"id":"mod_b:stick_b"}}"#,
            )
            .unwrap();
            z.finish().unwrap();
        }

        // Broken SNBT file in config/ftbquests
        fs::create_dir_all(dir.path().join("config/ftbquests")).unwrap();
        fs::write(
            dir.path().join("config/ftbquests/broken.snbt"),
            "{ title: \"Broken\", quests: [ { id: \"1\" }\n",
        )
        .unwrap();

        let report = run_diagnostic_suites(
            dir.path(),
            &["lint".to_string(), "scripts".to_string()],
            50.0,
        );

        assert!(report
            .issues
            .iter()
            .any(|i| i.suite == "lint" && i.message.contains("Client-only mod")));
        assert!(report
            .issues
            .iter()
            .any(|i| i.suite == "lint" && i.message.contains("SNBT syntax error")));
        assert!(report.issues.iter().any(|i| {
            i.suite == "scripts"
                && i.message.contains("Duplicate crafting recipe collision")
                && i.message.contains("mod_a:custom_stick")
                && i.message.contains("mod_b:other_stick")
        }));
    }

    #[test]
    fn parses_missing_dep_and_java_mismatch_from_latest_log() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("logs")).unwrap();
        fs::write(
            dir.path().join("logs/latest.log"),
            "[main/ERROR]: Mod resolution failed: foo requires any version of bar\njava.lang.UnsupportedClassVersionError: class file version 65.0\n",
        )
        .unwrap();

        let diags = diagnose_workspace(dir.path());
        assert_eq!(diags.len(), 2);
        assert_eq!(diags[0].severity, Severity::Error);
        assert_eq!(diags[1].severity, Severity::Error);
    }

    #[test]
    fn detects_mcreator_risk_and_advises_performance_mods_and_jvm_flags() {
        let dir = tempdir().unwrap();
        init_pack(dir.path(), "PerfPack", "1.21.1", ModLoader::Fabric).unwrap();
        let mods = dir.path().join("mods");
        fs::create_dir_all(&mods).unwrap();

        // High-risk MCreator mod (net/mcreator + worldgen)
        {
            let f = fs::File::create(mods.join("mcreator_biomes.jar")).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            z.start_file("fabric.mod.json", opts).unwrap();
            z.write_all(br#"{"id":"mcreator_biomes","description":"Made with MCreator"}"#)
                .unwrap();
            z.start_file("net/mcreator/biomes/BiomesMod.class", opts)
                .unwrap();
            z.write_all(b"class").unwrap();
            z.start_file("data/mcreator_biomes/worldgen/biome/lava.json", opts)
                .unwrap();
            z.write_all(b"{}").unwrap();
            z.finish().unwrap();
        }
        // Low-risk MCreator mod (simple item only)
        {
            let f = fs::File::create(mods.join("mcreator_decor.jar")).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            z.start_file("fabric.mod.json", opts).unwrap();
            z.write_all(br#"{"id":"mcreator_decor"}"#).unwrap();
            z.start_file("net/mcreator/decor/DecorMod.class", opts)
                .unwrap();
            z.write_all(b"class").unwrap();
            z.finish().unwrap();
        }

        let badges = scan_mcreator_mods(dir.path());
        assert_eq!(badges.get("mcreator_biomes").unwrap().risk, "high");
        assert_eq!(badges.get("mcreator_decor").unwrap().risk, "low");

        // Perf advisor + JVM sanity
        let manifest = PackManifest::load(dir.path()).unwrap();
        let mut installed: HashSet<String> = ["starlight", "sodium", "optifine"]
            .into_iter()
            .map(String::from)
            .collect();
        for i in 0..105 {
            installed.insert(format!("dummy_mod_{i}"));
        }
        let mut issues = Vec::new();
        advise_performance_mods(
            &manifest,
            &installed,
            Some("-Xms4G -Xmx16G -XX:+UseG1GC"),
            &mut issues,
        );
        assert!(issues.iter().any(|i| i.message.contains("Starlight is redundant")));
        assert!(issues.iter().any(|i| i.message.contains("Sodium and OptiFine")));
        assert!(issues.iter().any(|i| i.message.contains("no baseline memory/tick optimizer")));
        assert!(issues.iter().any(|i| i.message.contains("JVM heap mismatch")));
        assert!(issues.iter().any(|i| i.message.contains("Generational ZGC") || i.suggested_fix.as_deref().unwrap_or("").contains("Generational ZGC")));
    }

    #[test]
    fn parses_gc_log_with_leak_heuristic_and_ranks_spark_culprits() {
        let gc_sample = concat!(
            "[2026-12-08T01:00:01Z][10.0s][info][gc] GC(0) Pause Young (Normal) 1200M->400M(4096M) 12.5ms\n",
            "[2026-12-08T01:00:11Z][20.0s][info][gc] GC(1) Pause Young (Normal) 1500M->550M(4096M) 18.0ms\n",
            "[2026-12-08T01:00:21Z][30.0s][info][gc] GC(2) Pause Young (Normal) 1800M->720M(4096M) 25.0ms\n",
            "[2026-12-08T01:00:31Z][40.0s][info][gc] GC(3) Pause Young (Normal) 2400M->980M(4096M) 45.5ms\n"
        );
        let gc = parse_gc_log(gc_sample, 4096.0);
        assert_eq!(gc.pause_count, 4);
        assert_eq!(gc.peak_heap_mb, 2400.0);
        assert_eq!(gc.max_pause_ms, 45.5);
        assert!(gc.leak_suspected);

        let spark_sample = concat!(
            "32.5% com.simibubi.create.content.kinetics.KineticBlockEntity.tick\n",
            "14.0% mezz.jei.common.Internal.tick\n"
        );
        let culprits = rank_spark_culprits(spark_sample, 40.0, None);
        assert_eq!(culprits.len(), 2);
        assert_eq!(culprits[0].sample_pct, 32.5);
        assert_eq!(culprits[0].est_mspt, 13.0);
    }
}
