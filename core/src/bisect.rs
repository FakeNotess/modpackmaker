use crate::error::{CoreError, Result};
use crate::java::{run_headless_server_args, run_server_smoke_test};
use crate::manifest::PackManifest;
use crate::server_runner::{
    cleanup_runner_temp_files, ensure_java_for_mc, ensure_managed_server,
    stage_workspace_into_runner,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use zip::ZipArchive;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BisectOracle {
    #[default]
    Crash,
    LogRegex { pattern: String },
    Mspt { max_mspt: f64 },
    MissingId { target_id: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BisectResult {
    pub culprit: Option<String>,
    pub steps_taken: usize,
    pub summary: String,
    #[serde(default)]
    pub dependency_edges: usize,
    #[serde(default)]
    pub oracle: String,
}

/// Evaluate whether a headless run directory passes the selected symptom oracle.
pub fn evaluate_oracle_pass(
    run_dir: &Path,
    boot_passed: bool,
    oracle: &BisectOracle,
) -> bool {
    match oracle {
        BisectOracle::Crash => boot_passed,
        BisectOracle::LogRegex { pattern } => {
            if !boot_passed {
                return false;
            }
            let log_path = run_dir.join("logs").join("latest.log");
            if let Ok(text) = std::fs::read_to_string(&log_path) {
                !text.contains(pattern)
            } else {
                true
            }
        }
        BisectOracle::Mspt { max_mspt } => {
            if !boot_passed {
                return false;
            }
            let report = crate::diagnostics_suite::run_diagnostic_suites(
                run_dir,
                &["stress".to_string()],
                *max_mspt,
            );
            report.avg_mspt.map(|m| m <= *max_mspt).unwrap_or(true)
        }
        BisectOracle::MissingId { target_id } => {
            if !boot_passed {
                return false;
            }
            let dump = run_dir.join(".studio/dumps/gear_stats.json");
            if let Ok(text) = std::fs::read_to_string(&dump) {
                text.contains(target_id)
            } else {
                true
            }
        }
    }
}

/// Hard-dependency DAG mapping each `.jar` filename to the set of required library `.jar` filenames.
#[derive(Debug, Clone, Default)]
pub struct ModDependencyDag {
    pub jar_to_mod_ids: BTreeMap<String, Vec<String>>,
    pub mod_id_to_jar: HashMap<String, String>,
    pub hard_deps: BTreeMap<String, BTreeSet<String>>,
}

impl ModDependencyDag {
    /// Inspect `mods_dir` jars (`fabric.mod.json`, `META-INF/mods.toml`, `META-INF/neoforge.mods.toml`)
    /// to construct a hard-dependency DAG so library mods are never disabled without their dependents.
    pub fn from_mods_dir(mods_dir: &Path, jars: &[String]) -> Self {
        let mut dag = Self::default();
        let mut raw_deps: Vec<(String, Vec<String>)> = Vec::new();

        for jar in jars {
            let path = mods_dir.join(jar);
            let (mod_ids, req_dep_ids) = inspect_jar_metadata(&path);
            for id in &mod_ids {
                dag.mod_id_to_jar.insert(id.clone(), jar.clone());
            }
            dag.jar_to_mod_ids.insert(jar.clone(), mod_ids);
            raw_deps.push((jar.clone(), req_dep_ids));
        }

        for (jar, dep_ids) in raw_deps {
            let mut dep_jars = BTreeSet::new();
            for dep_id in dep_ids {
                if let Some(dep_jar) = dag.mod_id_to_jar.get(&dep_id) {
                    if dep_jar != &jar {
                        dep_jars.insert(dep_jar.clone());
                    }
                }
            }
            dag.hard_deps.insert(jar, dep_jars);
        }

        dag
    }

    pub fn edge_count(&self) -> usize {
        self.hard_deps.values().map(|s| s.len()).sum()
    }

    /// Return `subset` expanded with the transitive closure of all required dependency jars.
    pub fn expand_with_dependencies(&self, subset: &[String]) -> Vec<String> {
        let mut active: BTreeSet<String> = subset.iter().cloned().collect();
        let mut stack: Vec<String> = subset.to_vec();

        while let Some(jar) = stack.pop() {
            if let Some(deps) = self.hard_deps.get(&jar) {
                for dep in deps {
                    if active.insert(dep.clone()) {
                        stack.push(dep.clone());
                    }
                }
            }
        }

        active.into_iter().collect()
    }

    /// Return jars that are NOT required by any other jar first (leaf/feature mods),
    /// falling back to all jars if every jar is depended on.
    pub fn leaf_candidates(&self, all_jars: &[String]) -> Vec<String> {
        let mut depended_on: HashSet<&str> = HashSet::new();
        for deps in self.hard_deps.values() {
            for dep in deps {
                depended_on.insert(dep.as_str());
            }
        }
        let leaves: Vec<String> = all_jars
            .iter()
            .filter(|j| !depended_on.contains(j.as_str()))
            .cloned()
            .collect();
        if leaves.is_empty() {
            all_jars.to_vec()
        } else {
            leaves
        }
    }
}

fn inspect_jar_metadata(jar_path: &Path) -> (Vec<String>, Vec<String>) {
    let Ok(file) = std::fs::File::open(jar_path) else {
        return (Vec::new(), Vec::new());
    };
    let Ok(mut zip) = ZipArchive::new(file) else {
        return (Vec::new(), Vec::new());
    };

    // 1. Fabric / Quilt (`fabric.mod.json`)
    if let Ok(mut entry) = zip.by_name("fabric.mod.json") {
        let mut raw = String::new();
        if entry.read_to_string(&mut raw).is_ok() {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                let mut ids = Vec::new();
                if let Some(id) = val.get("id").and_then(|v| v.as_str()) {
                    ids.push(id.to_ascii_lowercase());
                }
                let mut deps = Vec::new();
                if let Some(dep_obj) = val.get("depends").and_then(|v| v.as_object()) {
                    for dep_id in dep_obj.keys() {
                        let lower = dep_id.to_ascii_lowercase();
                        if !matches!(
                            lower.as_str(),
                            "minecraft" | "java" | "fabricloader" | "fabric-loader" | "quilt_loader"
                        ) {
                            deps.push(lower);
                        }
                    }
                }
                return (ids, deps);
            }
        }
    }

    // 2. NeoForge / Forge (`META-INF/neoforge.mods.toml` or `META-INF/mods.toml`)
    for toml_name in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Ok(mut entry) = zip.by_name(toml_name) {
            let mut raw = String::new();
            if entry.read_to_string(&mut raw).is_ok() {
                if let Ok(val) = toml::from_str::<toml::Value>(&raw) {
                    let mut ids = Vec::new();
                    if let Some(mods) = val.get("mods").and_then(|v| v.as_array()) {
                        for m in mods {
                            if let Some(id) = m.get("modId").and_then(|v| v.as_str()) {
                                ids.push(id.to_ascii_lowercase());
                            }
                        }
                    }
                    let mut deps = Vec::new();
                    if let Some(dep_table) = val.get("dependencies").and_then(|v| v.as_table()) {
                        for dep_list in dep_table.values() {
                            if let Some(arr) = dep_list.as_array() {
                                for dep in arr {
                                    let mandatory = dep
                                        .get("mandatory")
                                        .and_then(|v| v.as_bool())
                                        .unwrap_or(false);
                                    let req_type = dep
                                        .get("type")
                                        .and_then(|v| v.as_str())
                                        .map(|s| s.eq_ignore_ascii_case("required"))
                                        .unwrap_or(false);
                                    if mandatory || req_type {
                                        if let Some(dep_id) =
                                            dep.get("modId").and_then(|v| v.as_str())
                                        {
                                            let lower = dep_id.to_ascii_lowercase();
                                            if !matches!(
                                                lower.as_str(),
                                                "minecraft" | "forge" | "neoforge" | "java"
                                            ) {
                                                deps.push(lower);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    return (ids, deps);
                }
            }
        }
    }

    (Vec::new(), Vec::new())
}

/// Pure binary-search helper that finds a single failing item given a predicate `test_fn(active_subset) -> bool`
/// where `true` means PASS (healthy) and `false` means FAIL (crash reproduced).
pub fn binary_search_culprit<F>(items: &[String], mut test_fn: F) -> (Option<String>, usize)
where
    F: FnMut(&[String]) -> bool,
{
    if items.is_empty() {
        return (None, 0);
    }
    let mut candidates: Vec<String> = items.to_vec();
    let mut steps = 0usize;

    while candidates.len() > 1 {
        let mid = candidates.len() / 2;
        let left = &candidates[..mid];
        steps += 1;
        if !test_fn(left) {
            candidates = left.to_vec();
        } else {
            candidates = candidates[mid..].to_vec();
        }
    }

    (candidates.into_iter().next(), steps)
}

/// Dependency-aware binary search: searches leaf/feature mod candidates while always enabling
/// the transitive closure of their hard dependencies in `dag` so missing-dependency false positives
/// never derail bisection.
pub fn binary_search_culprit_dag<F>(
    all_jars: &[String],
    dag: &ModDependencyDag,
    mut test_fn: F,
) -> (Option<String>, usize)
where
    F: FnMut(&[String]) -> bool,
{
    let candidates = dag.leaf_candidates(all_jars);
    binary_search_culprit(&candidates, |subset| {
        let expanded = dag.expand_with_dependencies(subset);
        test_fn(&expanded)
    })
}

/// Automatically bisect enabled `.jar` files in `<workspace>/mods/` using headless server smoke tests
/// and a hard-dependency DAG to pinpoint which mod causes a startup crash. Restores all `.jar` files when finished.
pub fn bisect_mods(
    workspace_dir: &Path,
    server_jar: &Path,
    java_bin: Option<&str>,
    timeout_secs: u64,
) -> Result<BisectResult> {
    let mods_dir = workspace_dir.join("mods");
    if !mods_dir.is_dir() {
        return Err(CoreError::Other("No mods/ directory found to bisect.".to_string()));
    }

    let mut active_jars: Vec<String> = std::fs::read_dir(&mods_dir)?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".jar") {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    active_jars.sort();

    if active_jars.is_empty() {
        return Ok(BisectResult {
            culprit: None,
            steps_taken: 0,
            summary: "No enabled .jar files in mods/ to bisect.".to_string(),
            dependency_edges: 0,
            oracle: "crash".to_string(),
        });
    }

    let dag = ModDependencyDag::from_mods_dir(&mods_dir, &active_jars);
    let dependency_edges = dag.edge_count();

    // Verify baseline actually fails first
    let baseline = run_server_smoke_test(workspace_dir, server_jar, java_bin, timeout_secs)?;
    if baseline.passed {
        return Ok(BisectResult {
            culprit: None,
            steps_taken: 1,
            summary: "Baseline smoke test already passed — no crash to bisect.".to_string(),
            dependency_edges,
            oracle: "crash".to_string(),
        });
    }

    let all_jars = active_jars.clone();
    let (culprit, steps) = binary_search_culprit_dag(&active_jars, &dag, |expanded_subset| {
        let _ = apply_jar_subset(&mods_dir, &all_jars, expanded_subset);
        run_server_smoke_test(workspace_dir, server_jar, java_bin, timeout_secs)
            .map(|r| r.passed)
            .unwrap_or(false)
    });

    // Always restore original enabled state
    let _ = apply_jar_subset(&mods_dir, &all_jars, &all_jars);

    let summary = match &culprit {
        Some(jar) => format!(
            "Likely culprit isolated in {steps} step(s) (DAG edges: {dependency_edges}): {jar}"
        ),
        None => "Could not isolate a single culprit mod.".to_string(),
    };

    Ok(BisectResult {
        culprit,
        steps_taken: steps + 1,
        summary,
        dependency_edges,
        oracle: "crash".to_string(),
    })
}

fn apply_jar_subset(mods_dir: &Path, all_jars: &[String], enabled_subset: &[String]) -> Result<()> {
    for jar in all_jars {
        let should_enable = enabled_subset.contains(jar);
        let active: PathBuf = mods_dir.join(jar);
        let disabled: PathBuf = mods_dir.join(format!("{jar}.disabled"));

        if should_enable && disabled.exists() && !active.exists() {
            std::fs::rename(disabled, active)?;
        } else if !should_enable && active.exists() && !disabled.exists() {
            std::fs::rename(active, disabled)?;
        }
    }
    Ok(())
}

/// 1-Click automatic headless bisect using the default `Crash` symptom oracle.
pub async fn run_auto_bisect(
    workspace_dir: &Path,
    preferred_java: Option<&str>,
    timeout_secs: u64,
) -> Result<BisectResult> {
    run_auto_bisect_with_oracle(workspace_dir, preferred_java, timeout_secs, BisectOracle::Crash)
        .await
}

/// Generalized "Bisect Any Symptom" engine: auto-downloads Java + managed server JAR,
/// stages enabled mods into an isolated runner, builds a hard-dependency DAG, and
/// binary-searches using `oracle` (`Crash`, `LogRegex`, `Mspt`, or `MissingId`).
pub async fn run_auto_bisect_with_oracle(
    workspace_dir: &Path,
    preferred_java: Option<&str>,
    timeout_secs: u64,
    oracle: BisectOracle,
) -> Result<BisectResult> {
    let oracle_label = match &oracle {
        BisectOracle::Crash => "crash".to_string(),
        BisectOracle::LogRegex { pattern } => format!("regex:{pattern}"),
        BisectOracle::Mspt { max_mspt } => format!("mspt<={max_mspt}"),
        BisectOracle::MissingId { target_id } => format!("id:{target_id}"),
    };
    let manifest = PackManifest::load(workspace_dir)?;
    let java_bin = ensure_java_for_mc(&manifest.mc_version, preferred_java).await?;
    let prepared = ensure_managed_server(&manifest.mc_version, manifest.loader, &java_bin).await?;
    let jars = stage_workspace_into_runner(workspace_dir, &prepared.runner_dir)?;

    if jars.is_empty() {
        cleanup_runner_temp_files(&prepared.runner_dir);
        return Ok(BisectResult {
            culprit: None,
            steps_taken: 0,
            summary: "No enabled .jar files found in mods/ to bisect.".to_string(),
            dependency_edges: 0,
            oracle: oracle_label,
        });
    }

    let runner_dir = prepared.runner_dir.clone();
    let launch_args = prepared.launch_args.clone();
    let java_owned = prepared.java_bin.clone();

    tokio::task::spawn_blocking(move || {
        let runner_mods = runner_dir.join("mods");
        let dag = ModDependencyDag::from_mods_dir(&runner_mods, &jars);
        let dependency_edges = dag.edge_count();

        let baseline =
            run_headless_server_args(&runner_dir, &java_owned, &launch_args, timeout_secs)?;
        if evaluate_oracle_pass(&runner_dir, baseline.passed, &oracle) {
            cleanup_runner_temp_files(&runner_dir);
            return Ok(BisectResult {
                culprit: None,
                steps_taken: 1,
                summary: format!(
                    "Baseline passed oracle `{oracle_label}` with all mods enabled — no fault to bisect."
                ),
                dependency_edges,
                oracle: oracle_label,
            });
        }

        let (culprit, steps) = binary_search_culprit_dag(&jars, &dag, |expanded_subset| {
            for jar in &jars {
                let want_enabled = expanded_subset.iter().any(|a| a == jar);
                let enabled_path = runner_mods.join(jar);
                let disabled_path = runner_mods.join(format!("{jar}.disabled"));
                if want_enabled && disabled_path.is_file() {
                    let _ = std::fs::rename(&disabled_path, &enabled_path);
                } else if !want_enabled && enabled_path.is_file() {
                    let _ = std::fs::rename(&enabled_path, &disabled_path);
                }
            }
            let boot_ok =
                run_headless_server_args(&runner_dir, &java_owned, &launch_args, timeout_secs)
                    .map(|r| r.passed)
                    .unwrap_or(false);
            evaluate_oracle_pass(&runner_dir, boot_ok, &oracle)
        });

        cleanup_runner_temp_files(&runner_dir);

        let summary = match &culprit {
            Some(c) => format!(
                "Isolated culprit `{c}` for oracle `{oracle_label}` in {steps} DAG-aware step(s)."
            ),
            None => "Could not isolate a single culprit mod.".to_string(),
        };

        Ok(BisectResult {
            culprit,
            steps_taken: steps,
            summary,
            dependency_edges,
            oracle: oracle_label,
        })
    })
    .await
    .map_err(|e| CoreError::Other(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;

    #[test]
    fn binary_search_isolates_crashing_mod() {
        let mods: Vec<String> = (1..=16).map(|i| format!("mod-{i}.jar")).collect();
        let bad = "mod-11.jar";
        let (culprit, steps) =
            binary_search_culprit(&mods, |subset| !subset.iter().any(|m| m == bad));
        assert_eq!(culprit.as_deref(), Some(bad));
        assert_eq!(steps, 4); // log2(16) == 4
    }

    #[test]
    fn dag_bisect_keeps_required_libraries_enabled_and_isolates_culprit() {
        let dir = tempdir().unwrap();
        let mods = dir.path();

        // Create library jar (fabric-api) + 4 feature mods depending on it
        let write_fabric_jar = |filename: &str, id: &str, dep: Option<&str>| {
            let file = std::fs::File::create(mods.join(filename)).unwrap();
            let mut z = zip::ZipWriter::new(file);
            let opts = SimpleFileOptions::default();
            z.start_file("fabric.mod.json", opts).unwrap();
            let json = match dep {
                Some(d) => format!(r#"{{"id":"{id}","depends":{{"{d}":"*"}}}}"#),
                None => format!(r#"{{"id":"{id}"}}"#),
            };
            z.write_all(json.as_bytes()).unwrap();
            z.finish().unwrap();
        };

        write_fabric_jar("00-corelib.jar", "corelib", None);
        write_fabric_jar("mod-a.jar", "mod_a", Some("corelib"));
        write_fabric_jar("mod-b.jar", "mod_b", Some("corelib"));
        write_fabric_jar("mod-c.jar", "mod_c", Some("corelib"));
        write_fabric_jar("mod-d.jar", "mod_d", Some("corelib"));

        let jars: Vec<String> = vec![
            "00-corelib.jar",
            "mod-a.jar",
            "mod-b.jar",
            "mod-c.jar",
            "mod-d.jar",
        ]
        .into_iter()
        .map(String::from)
        .collect();

        let dag = ModDependencyDag::from_mods_dir(mods, &jars);
        assert_eq!(dag.edge_count(), 4);

        // Simulated server: crashes if any feature mod is enabled WITHOUT corelib,
        // OR if mod-c.jar is enabled (deliberate Mixin conflict).
        let (culprit, steps) = binary_search_culprit_dag(&jars, &dag, |active| {
            let has_core = active.iter().any(|j| j == "00-corelib.jar");
            let has_any_feature = active.iter().any(|j| j.starts_with("mod-"));
            if has_any_feature && !has_core {
                return false; // missing dependency crash!
            }
            !active.iter().any(|j| j == "mod-c.jar")
        });

        assert_eq!(culprit.as_deref(), Some("mod-c.jar"));
        assert_eq!(steps, 2);
    }
}
