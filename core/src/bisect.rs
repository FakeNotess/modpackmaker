use crate::error::{CoreError, Result};
use crate::java::run_server_smoke_test;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BisectResult {
    pub culprit: Option<String>,
    pub steps_taken: usize,
    pub summary: String,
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

/// Automatically bisect enabled `.jar` files in `<workspace>/mods/` using headless server smoke tests
/// to pinpoint which mod causes a startup crash. Restores all `.jar` files when finished.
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
        });
    }

    // Verify baseline actually fails first
    let baseline = run_server_smoke_test(workspace_dir, server_jar, java_bin, timeout_secs)?;
    if baseline.passed {
        return Ok(BisectResult {
            culprit: None,
            steps_taken: 1,
            summary: "Baseline smoke test already passed — no crash to bisect.".to_string(),
        });
    }

    let all_jars = active_jars.clone();
    let (culprit, steps) = binary_search_culprit(&active_jars, |subset| {
        let _ = apply_jar_subset(&mods_dir, &all_jars, subset);
        run_server_smoke_test(workspace_dir, server_jar, java_bin, timeout_secs)
            .map(|r| r.passed)
            .unwrap_or(false)
    });

    // Always restore original enabled state
    let _ = apply_jar_subset(&mods_dir, &all_jars, &all_jars);

    let summary = match &culprit {
        Some(jar) => format!("Likely culprit isolated in {steps} step(s): {jar}"),
        None => "Could not isolate a single culprit mod.".to_string(),
    };

    Ok(BisectResult {
        culprit,
        steps_taken: steps + 1,
        summary,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_search_isolates_crashing_mod() {
        let mods: Vec<String> = (1..=16).map(|i| format!("mod-{i}.jar")).collect();
        let bad = "mod-11.jar";
        let (culprit, steps) = binary_search_culprit(&mods, |subset| !subset.iter().any(|m| m == bad));
        assert_eq!(culprit.as_deref(), Some(bad));
        assert_eq!(steps, 4); // log2(16) == 4
    }
}
