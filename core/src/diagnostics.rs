use crate::manifest::{PackLock, PackManifest};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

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

/// Inspect workspace integrity (`pack.toml`, `pack.lock`, `mods/`) and parse `logs/latest.log`
/// + newest crash report if present, mapping log errors to installed mods when possible.
pub fn diagnose_workspace(workspace_dir: &Path) -> Vec<DiagnosticItem> {
    let mut items = Vec::new();
    let mut installed_slugs: Vec<String> = Vec::new();

    // 1. Check manifest, lockfile, and mods/ jar sync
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
            let mut seen_slugs: std::collections::HashMap<String, String> =
                std::collections::HashMap::new();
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

            if let Ok(entries) = std::fs::read_dir(&mods_dir) {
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

    // 2. Parse logs/latest.log if present
    let latest_log = workspace_dir.join("logs").join("latest.log");
    if latest_log.is_file() {
        if let Ok(text) = std::fs::read_to_string(&latest_log) {
            parse_log_text(&text, "logs/latest.log", &installed_slugs, &mut items);
        }
    }

    // 3. Parse newest crash report in crash-reports/ if present
    let crash_dir = workspace_dir.join("crash-reports");
    if crash_dir.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&crash_dir) {
            let mut files: Vec<_> = entries
                .flatten()
                .filter(|e| e.path().is_file())
                .collect();
            files.sort_by_key(|e| e.file_name());
            if let Some(newest) = files.last() {
                if let Ok(text) = std::fs::read_to_string(newest.path()) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parses_missing_dep_and_java_mismatch_from_latest_log() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("logs")).unwrap();
        std::fs::write(
            dir.path().join("logs/latest.log"),
            "[main/ERROR]: Mod resolution failed: foo requires any version of bar\njava.lang.UnsupportedClassVersionError: class file version 65.0\n",
        )
        .unwrap();

        let diags = diagnose_workspace(dir.path());
        assert_eq!(diags.len(), 2);
        assert_eq!(diags[0].severity, Severity::Error);
        assert_eq!(diags[1].severity, Severity::Error);
    }
}
