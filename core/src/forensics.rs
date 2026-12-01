use crate::cache_db::{extract_jar_package_prefixes, PackageModMatch};
use crate::error::{CoreError, Result};
use crate::manifest::{PackLock, PackManifest};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use zip::ZipArchive;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuspectMod {
    pub mod_slug: String,
    pub mod_name: String,
    pub pw_toml_path: String,
    pub confidence: String, // "High" | "Medium" | "Low"
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tier1ForensicsReport {
    pub log_path: String,
    pub signature: String,
    pub summary: String,
    pub exception_class: Option<String>,
    pub exception_message: Option<String>,
    pub first_blamed_frame: Option<String>,
    pub culprit_mod: Option<String>,
    pub culprit_pw_toml: Option<String>,
    pub confidence: String,
    pub suspects: Vec<SuspectMod>,
    pub implicated_file: Option<String>,
    pub implicated_line: Option<usize>,
    pub mixin_target_class: Option<String>,
    pub mixin_source_class: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MixinCollisionEntry {
    pub target_class: String,
    pub mod_slug: String,
    pub mixin_config: String,
    pub mixin_classes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileContextSlice {
    pub path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuspectManifestContext {
    pub mod_slug: String,
    pub pw_toml_path: String,
    pub pw_toml_content: String,
}

/// Tier 2 headless AI forensics bundle (CLI & MCP only — no GUI).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tier2AiBundle {
    pub tier1_summary: Tier1ForensicsReport,
    pub correlated_timeline: Vec<String>,
    pub mixin_collisions: Vec<MixinCollisionEntry>,
    pub suspect_mod_manifests: Vec<SuspectManifestContext>,
    pub relevant_file_slices: Vec<FileContextSlice>,
    pub suggested_mcp_actions: Vec<Value>,
    pub truncated_for_budget: bool,
}

/// Resolve the log file path: explicit path if given, else newest `crash-reports/crash-*.txt`,
/// else `logs/latest.log`.
pub fn resolve_default_log_path(workspace_dir: &Path, explicit: Option<&str>) -> Result<PathBuf> {
    if let Some(raw) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(raw);
        let full = if p.is_absolute() {
            p
        } else {
            workspace_dir.join(p)
        };
        if full.is_file() {
            return Ok(full);
        }
        return Err(CoreError::Other(format!(
            "Log file not found: {}",
            full.display()
        )));
    }

    let crash_dir = workspace_dir.join("crash-reports");
    if crash_dir.is_dir() {
        let mut crashes: Vec<PathBuf> = fs::read_dir(&crash_dir)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        crashes.sort();
        if let Some(newest) = crashes.pop() {
            return Ok(newest);
        }
    }

    let latest = workspace_dir.join("logs").join("latest.log");
    if latest.is_file() {
        return Ok(latest);
    }

    Err(CoreError::Other(
        "No crash reports or logs/latest.log found in workspace.".to_string(),
    ))
}

/// Build an in-memory package-prefix -> mod map from `mods/*.jar` (and `index.toml` metadata),
/// mirroring the SQLite `mod_packages` table for fast deterministic stack attribution.
fn build_workspace_package_map(workspace_dir: &Path) -> HashMap<String, PackageModMatch> {
    let mut map = HashMap::new();
    let manifest = PackManifest::load(workspace_dir).ok();
    let lock = manifest
        .as_ref()
        .and_then(|m| PackLock::load_or_empty(workspace_dir, &m.mc_version, m.loader).ok());

    let mut meta_by_jar: HashMap<String, (String, String)> = HashMap::new();
    if let Some(l) = lock {
        for m in l.locked_mods {
            meta_by_jar.insert(m.filename, (m.slug, m.name));
        }
    }

    let mods_dir = workspace_dir.join("mods");
    if let Ok(entries) = fs::read_dir(&mods_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            let fname = entry.file_name().to_string_lossy().to_string();
            if !p.is_file() || !fname.ends_with(".jar") {
                continue;
            }
            let (slug, name) = meta_by_jar.get(&fname).cloned().unwrap_or_else(|| {
                let s = fname.trim_end_matches(".jar").to_string();
                (s.clone(), s)
            });
            let pw_toml_path = format!("mods/{slug}.pw.toml");
            for prefix in extract_jar_package_prefixes(&p) {
                map.entry(prefix.clone()).or_insert_with(|| PackageModMatch {
                    package_prefix: prefix,
                    mod_slug: slug.clone(),
                    mod_name: name.clone(),
                    pw_toml_path: pw_toml_path.clone(),
                });
            }
        }
    }
    map
}

fn lookup_package(
    pkg_map: &HashMap<String, PackageModMatch>,
    class_name: &str,
) -> Option<PackageModMatch> {
    let normalized = class_name.trim().replace('/', ".");
    let parts: Vec<&str> = normalized.split('.').collect();
    if parts.len() < 2 {
        return None;
    }
    for depth in (2..=parts.len().min(4)).rev() {
        let cand = parts[..depth].join(".");
        if let Some(found) = pkg_map.get(&cand) {
            return Some(found.clone());
        }
    }
    None
}

/// Tier 1 Deterministic Forensics Engine (zero AI calls, sub-second).
pub fn analyze_log_tier1(
    workspace_dir: &Path,
    log_path: Option<&str>,
) -> Result<Tier1ForensicsReport> {
    let resolved = resolve_default_log_path(workspace_dir, log_path)?;
    let raw = fs::read_to_string(&resolved)?;
    let display_path = resolved
        .strip_prefix(workspace_dir)
        .unwrap_or(&resolved)
        .to_string_lossy()
        .replace('\\', "/");

    Ok(analyze_log_text_tier1(workspace_dir, &display_path, &raw))
}

/// Pure text analyzer for Tier 1 (also callable directly on dropped/imported log content).
pub fn analyze_log_text_tier1(
    workspace_dir: &Path,
    display_path: &str,
    raw: &str,
) -> Tier1ForensicsReport {
    let pkg_map = build_workspace_package_map(workspace_dir);
    let mut signature = "unknown".to_string();
    let mut summary = "No fatal failure signature matched.".to_string();
    let mut exception_class: Option<String> = None;
    let mut exception_message: Option<String> = None;
    let mut first_blamed_frame: Option<String> = None;
    let mut implicated_file: Option<String> = None;
    let mut implicated_line: Option<usize> = None;
    let mut mixin_target_class: Option<String> = None;
    let mut mixin_source_class: Option<String> = None;
    let mut suspects: Vec<SuspectMod> = Vec::new();
    let mut seen_suspects: HashSet<String> = HashSet::new();

    // 1. Detect high-priority failure signatures
    if raw.contains("MixinApplyError") || raw.contains("MixinTransformerError") {
        signature = "mixin_conflict".to_string();
        summary = "Mixin injection/transformation conflict between mods.".to_string();
    } else if raw.contains("A single server tick took")
        || raw.contains("ServerHangWatchdog")
        || raw.contains("Watching Server")
    {
        signature = "watchdog_hang".to_string();
        summary = "Server tick watchdog timeout (deadlock or severe tick hang).".to_string();
    } else if raw.contains("OutOfMemoryError") || raw.contains("A fatal error has been detected by the Java Runtime Environment") {
        signature = "oom_or_native".to_string();
        summary = "JVM OutOfMemoryError or native hs_err crash.".to_string();
    } else if raw.contains("Missing or unsupported mandatory dependencies")
        || raw.contains("Mod resolution failed")
        || raw.contains("requires any version of")
    {
        signature = "missing_dependency".to_string();
        summary = "Missing or incompatible mandatory mod dependency.".to_string();
    } else if raw.contains("ClassNotFoundException") || raw.contains("NoSuchMethodError") || raw.contains("NoClassDefFoundError") {
        signature = "class_mismatch".to_string();
        summary = "Missing class or method — dependency version or MC/loader mismatch.".to_string();
    } else if raw.contains("kubejs/") || raw.contains("KubeJS") && (raw.contains("Error") || raw.contains("SyntaxError")) {
        signature = "kubejs_script_error".to_string();
        summary = "KubeJS script syntax or runtime error.".to_string();
    } else if raw.contains("JsonSyntaxException") || raw.contains("MalformedJsonException") {
        signature = "syntax_error".to_string();
        summary = "Malformed JSON/SNBT/config syntax.".to_string();
    }

    // 2. Parse lines for primary exception, Mixin details, KubeJS script lines, and stack frames
    for line in raw.lines() {
        let trimmed = line.trim();

        // Extract primary exception line
        if exception_class.is_none()
            && (trimmed.contains("Exception:")
                || trimmed.contains("Error:")
                || trimmed.starts_with("Caused by:"))
        {
            let clean = trimmed.trim_start_matches("Caused by:").trim();
            if let Some((cls, msg)) = clean.split_once(':') {
                exception_class = Some(cls.trim().to_string());
                exception_message = Some(msg.trim().to_string());
            }
        }

        // Extract Mixin details (e.g. "Mixin apply for mod foo failed foo.mixins.json:MyMixin -> net.minecraft.world.Level")
        if signature == "mixin_conflict" {
            if let Some(idx) = trimmed.find(".mixins.json:") {
                let before = &trimmed[..idx];
                let cfg_prefix = before.split_whitespace().last().unwrap_or("");
                let after = &trimmed[idx + 13..];
                let mixin_cls = after.split_whitespace().next().unwrap_or("").trim_end_matches(',');
                if !mixin_cls.is_empty() {
                    mixin_source_class = Some(format!("{cfg_prefix}.mixins.json:{mixin_cls}"));
                }
                if !cfg_prefix.is_empty() && seen_suspects.insert(cfg_prefix.to_string()) {
                    suspects.push(SuspectMod {
                        mod_slug: cfg_prefix.to_string(),
                        mod_name: cfg_prefix.to_string(),
                        pw_toml_path: format!("mods/{cfg_prefix}.pw.toml"),
                        confidence: "High".to_string(),
                        reason: format!("Mixin config `{cfg_prefix}.mixins.json` failed to apply."),
                    });
                }
            }
            if let Some(arrow_idx) = trimmed.find("-> ") {
                let target = trimmed[arrow_idx + 3..]
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches(|c| matches!(c, '\'' | '"' | ')' | ','));
                if target.contains('.') || target.contains('/') {
                    mixin_target_class = Some(target.replace('/', "."));
                }
            }
        }

        // Extract KubeJS / config file + line references (e.g., `kubejs/server_scripts/recipes.js:14`)
        if implicated_file.is_none() {
            for tok in trimmed.split_whitespace() {
                let clean = tok.trim_matches(|c| matches!(c, '(' | ')' | '[' | ']' | '\'' | '"' | ','));
                if clean.contains(".js:") || clean.contains(".snbt:") || clean.contains(".json:") {
                    if let Some((f, rest)) = clean.rsplit_once(':') {
                        if let Ok(ln) = rest.parse::<usize>() {
                            implicated_file = Some(f.to_string());
                            implicated_line = Some(ln);
                            break;
                        }
                    }
                }
            }
        }

        // Walk stack frames top-down, skipping core JVM/loader/vanilla frames
        if let Some(frame) = trimmed.strip_prefix("at ") {
            let class_method = frame.split('(').next().unwrap_or(frame).trim();
            // Strip leading module prefix like `TRANSFORMER/create@0.5.1/com.simibubi.create...`
            let class_only = class_method
                .rsplit('/')
                .next()
                .unwrap_or(class_method);
            let class_name = class_only
                .rsplit_once('.')
                .map(|(c, _)| c)
                .unwrap_or(class_only);

            if is_non_mod_frame(class_name) {
                continue;
            }
            if first_blamed_frame.is_none() {
                first_blamed_frame = Some(trimmed.to_string());
            }
            if let Some(matched) = lookup_package(&pkg_map, class_name) {
                if seen_suspects.insert(matched.mod_slug.clone()) {
                    let conf = if suspects.is_empty() { "High" } else { "Medium" };
                    suspects.push(SuspectMod {
                        mod_slug: matched.mod_slug,
                        mod_name: matched.mod_name,
                        pw_toml_path: matched.pw_toml_path,
                        confidence: conf.to_string(),
                        reason: format!("Blamed stack frame in `{class_name}`"),
                    });
                }
            } else if suspects.is_empty() {
                // Fallback: infer slug from 2nd/3rd package segment
                let segs: Vec<&str> = class_name.split('.').collect();
                if segs.len() >= 3 {
                    let guessed = segs[2].to_ascii_lowercase();
                    if seen_suspects.insert(guessed.clone()) {
                        suspects.push(SuspectMod {
                            mod_slug: guessed.clone(),
                            mod_name: guessed.clone(),
                            pw_toml_path: format!("mods/{guessed}.pw.toml"),
                            confidence: "Low".to_string(),
                            reason: format!("Inferred from stack frame `{class_name}`"),
                        });
                    }
                }
            }
        }
    }

    if signature == "kubejs_script_error" && suspects.is_empty() {
        suspects.push(SuspectMod {
            mod_slug: "kubejs".to_string(),
            mod_name: "KubeJS".to_string(),
            pw_toml_path: "mods/kubejs.pw.toml".to_string(),
            confidence: "High".to_string(),
            reason: "KubeJS script failure detected in log.".to_string(),
        });
    }

    let top = suspects.first();
    let culprit_mod = top.map(|s| s.mod_slug.clone());
    let culprit_pw_toml = top.map(|s| s.pw_toml_path.clone());
    let confidence = top
        .map(|s| s.confidence.clone())
        .unwrap_or_else(|| "Low".to_string());

    Tier1ForensicsReport {
        log_path: display_path.to_string(),
        signature,
        summary,
        exception_class,
        exception_message,
        first_blamed_frame,
        culprit_mod,
        culprit_pw_toml,
        confidence,
        suspects,
        implicated_file,
        implicated_line,
        mixin_target_class,
        mixin_source_class,
    }
}

fn is_non_mod_frame(class_name: &str) -> bool {
    const SKIP: &[&str] = &[
        "java.",
        "javax.",
        "sun.",
        "jdk.",
        "net.minecraft.",
        "com.mojang.",
        "cpw.mods.",
        "net.fabricmc.loader.",
        "net.neoforged.fml.",
        "net.minecraftforge.fml.",
        "org.spongepowered.asm.",
        "io.netty.",
        "com.google.",
    ];
    SKIP.iter().any(|p| class_name.starts_with(p))
}

/// Tier 2 AI-Integrated Deep Forensics Engine (CLI & MCP Only — No GUI).
/// Correlates multi-log timelines, builds Mixin collision matrices, attaches suspect `.pw.toml`
/// manifests & ±30-line file slices, and enforces `max_tokens` budget while preserving root
/// exception + Mixin collisions.
pub fn build_tier2_ai_bundle(
    workspace_dir: &Path,
    log_path: Option<&str>,
    max_tokens: usize,
) -> Result<Tier2AiBundle> {
    let tier1 = analyze_log_tier1(workspace_dir, log_path)?;
    let max_chars = max_tokens.max(500) * 4;

    // 1. Multi-log temporal correlation & spam deduplication
    let mut timeline = collect_correlated_timeline(workspace_dir);

    // 2. Mixin collision matrix across installed `mods/*.jar`
    let mixin_collisions =
        collect_mixin_collisions(workspace_dir, tier1.mixin_target_class.as_deref());

    // 3. Suspect `.pw.toml` manifests (top 3 suspects)
    let mut suspect_mod_manifests = Vec::new();
    for suspect in tier1.suspects.iter().take(3) {
        let p = workspace_dir.join(&suspect.pw_toml_path);
        if let Ok(content) = fs::read_to_string(&p) {
            suspect_mod_manifests.push(SuspectManifestContext {
                mod_slug: suspect.mod_slug.clone(),
                pw_toml_path: suspect.pw_toml_path.clone(),
                pw_toml_content: content,
            });
        }
    }

    // 4. Automated config & KubeJS script slicing (±30 lines around implicated line)
    let mut relevant_file_slices = Vec::new();
    if let Some(rel) = &tier1.implicated_file {
        let target_line = tier1.implicated_line.unwrap_or(1);
        if let Some(slice) = slice_workspace_file(workspace_dir, rel, target_line, 30) {
            relevant_file_slices.push(slice);
        }
    }

    // 5. Ready-to-invoke MCP actions for automated agent remediation
    let mut suggested_mcp_actions = Vec::new();
    if let Some(culprit) = &tier1.culprit_mod {
        if tier1.signature == "mixin_conflict" || tier1.signature == "watchdog_hang" {
            suggested_mcp_actions.push(json!({
                "tool": "mod_manage",
                "arguments": { "action": "toggle", "mod_id": culprit, "enabled": false }
            }));
            suggested_mcp_actions.push(json!({
                "tool": "bisect_crash",
                "arguments": { "mode": "bisect" }
            }));
        }
    }
    if let Some(rel) = &tier1.implicated_file {
        if rel.starts_with("config/") {
            suggested_mcp_actions.push(json!({
                "tool": "config_patch",
                "arguments": { "action": "read", "relative_path": rel }
            }));
        }
    }

    // 6. Enforce token budget while strictly preserving `tier1_summary` and `mixin_collisions`
    let mut truncated = false;
    let estimate_size = |tl: &[String], slices: &[FileContextSlice]| -> usize {
        let tl_sz: usize = tl.iter().map(|s| s.len()).sum();
        let sl_sz: usize = slices.iter().map(|s| s.content.len()).sum();
        let mx_sz: usize = mixin_collisions.len() * 120;
        let mf_sz: usize = suspect_mod_manifests
            .iter()
            .map(|m| m.pw_toml_content.len())
            .sum();
        tl_sz + sl_sz + mx_sz + mf_sz + 800
    };

    while estimate_size(&timeline, &relevant_file_slices) > max_chars && timeline.len() > 10 {
        timeline.remove(0);
        truncated = true;
    }
    if estimate_size(&timeline, &relevant_file_slices) > max_chars {
        for slice in &mut relevant_file_slices {
            if slice.content.len() > 1200 {
                slice.content.truncate(1200);
                slice.content.push_str("\n... [truncated for token budget]");
                truncated = true;
            }
        }
    }

    Ok(Tier2AiBundle {
        tier1_summary: tier1,
        correlated_timeline: timeline,
        mixin_collisions,
        suspect_mod_manifests,
        relevant_file_slices,
        suggested_mcp_actions,
        truncated_for_budget: truncated,
    })
}

fn collect_correlated_timeline(workspace_dir: &Path) -> Vec<String> {
    let candidates = [
        "logs/latest.log",
        "logs/kubejs/startup.log",
        "logs/kubejs/server.log",
    ];
    let mut raw_events: Vec<String> = Vec::new();
    for rel in candidates {
        let p = workspace_dir.join(rel);
        if let Ok(text) = fs::read_to_string(&p) {
            for line in text.lines() {
                if line.contains("WARN")
                    || line.contains("ERROR")
                    || line.contains("FATAL")
                    || line.contains("Exception")
                    || line.contains("Mixin")
                {
                    raw_events.push(format!("[{rel}] {}", line.trim()));
                }
            }
        }
    }

    // Deduplicate consecutive identical spam lines
    let mut deduped: Vec<String> = Vec::new();
    let mut i = 0;
    while i < raw_events.len() {
        let cur = &raw_events[i];
        let mut count = 1usize;
        while i + count < raw_events.len() && raw_events[i + count] == *cur {
            count += 1;
        }
        if count > 1 {
            deduped.push(format!("{cur} (repeated {count} times)"));
        } else {
            deduped.push(cur.clone());
        }
        i += count;
    }

    if deduped.len() > 80 {
        deduped.split_off(deduped.len() - 80)
    } else {
        deduped
    }
}

fn collect_mixin_collisions(
    workspace_dir: &Path,
    target_class: Option<&str>,
) -> Vec<MixinCollisionEntry> {
    let mut out = Vec::new();
    let mods_dir = workspace_dir.join("mods");
    let Ok(entries) = fs::read_dir(&mods_dir) else {
        return out;
    };

    let target_simple = target_class.map(|t| {
        t.rsplit(['.', '/'])
            .next()
            .unwrap_or(t)
            .to_ascii_lowercase()
    });

    let mut by_pkg_target: BTreeMap<String, Vec<MixinCollisionEntry>> = BTreeMap::new();

    for entry in entries.flatten() {
        let p = entry.path();
        let fname = entry.file_name().to_string_lossy().to_string();
        if !p.is_file() || !fname.ends_with(".jar") {
            continue;
        }
        let Ok(file) = fs::File::open(&p) else {
            continue;
        };
        let Ok(mut zip) = ZipArchive::new(file) else {
            continue;
        };
        let mod_slug = fname.trim_end_matches(".jar").to_string();
        for i in 0..zip.len() {
            let Ok(mut zf) = zip.by_index(i) else {
                continue;
            };
            let name = zf.name().to_string();
            if !name.ends_with("mixins.json") {
                continue;
            }
            let mut raw = String::new();
            if zf.read_to_string(&mut raw).is_err() {
                continue;
            }
            let Ok(val) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            let mut mixins = Vec::new();
            for key in ["mixins", "client", "server"] {
                if let Some(arr) = val.get(key).and_then(|v| v.as_array()) {
                    for item in arr {
                        if let Some(s) = item.as_str() {
                            mixins.push(s.to_string());
                        }
                    }
                }
            }
            if mixins.is_empty() {
                continue;
            }
            let matched = match &target_simple {
                Some(ts) => mixins
                    .iter()
                    .any(|m| m.to_ascii_lowercase().contains(ts)),
                None => true,
            };
            if matched {
                let entry_obj = MixinCollisionEntry {
                    target_class: target_class
                        .map(ToString::to_string)
                        .unwrap_or_else(|| "shared".to_string()),
                    mod_slug: mod_slug.clone(),
                    mixin_config: name,
                    mixin_classes: mixins,
                };
                by_pkg_target
                    .entry(entry_obj.target_class.clone())
                    .or_default()
                    .push(entry_obj);
            }
        }
    }

    for (_k, list) in by_pkg_target {
        if target_class.is_some() || list.len() >= 2 {
            out.extend(list);
        }
    }
    out
}

fn slice_workspace_file(
    workspace_dir: &Path,
    rel: &str,
    center_line: usize,
    radius: usize,
) -> Option<FileContextSlice> {
    let full = workspace_dir.join(rel);
    let raw = fs::read_to_string(&full).ok()?;
    let lines: Vec<&str> = raw.lines().collect();
    if lines.is_empty() {
        return None;
    }
    let start = center_line.saturating_sub(radius).max(1);
    let end = (center_line + radius).min(lines.len());
    let content = lines[start - 1..end]
        .iter()
        .enumerate()
        .map(|(i, l)| format!("{:>4} | {l}", start + i))
        .collect::<Vec<_>>()
        .join("\n");
    Some(FileContextSlice {
        path: rel.to_string(),
        start_line: start,
        end_line: end,
        content,
    })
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
    fn tier1_and_tier2_handle_mixin_watchdog_missing_dep_and_kubejs_crashes() {
        let dir = tempdir().unwrap();
        init_pack(dir.path(), "ForensicsTest", "1.21.1", ModLoader::Fabric).unwrap();
        let mods = dir.path().join("mods");
        fs::create_dir_all(&mods).unwrap();

        // Two mods declaring Mixins targeting `Level`
        for (jar, cfg, cls) in [
            ("alpha.jar", "alpha.mixins.json", "LevelTickMixin"),
            ("beta.jar", "beta.mixins.json", "LevelRendererMixin"),
        ] {
            let f = fs::File::create(mods.join(jar)).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            z.start_file(cfg, opts).unwrap();
            z.write_all(format!(r#"{{"mixins":["{cls}"]}}"#).as_bytes())
                .unwrap();
            z.start_file(
                format!("com/example/{}/Main.class", jar.trim_end_matches(".jar")),
                opts,
            )
            .unwrap();
            z.write_all(b"class").unwrap();
            z.finish().unwrap();
        }

        // 1. Mixin conflict crash report
        fs::create_dir_all(dir.path().join("crash-reports")).unwrap();
        let mixin_crash = "org.spongepowered.asm.mixin.transformer.throwables.MixinApplyError: Mixin apply for mod alpha failed alpha.mixins.json:LevelTickMixin -> net.minecraft.world.Level\n\tat com.example.alpha.Main.tick(Main.java:42)\n";
        fs::write(
            dir.path().join("crash-reports/crash-2026-12-01.txt"),
            mixin_crash,
        )
        .unwrap();

        let t1_mixin = analyze_log_tier1(dir.path(), None).unwrap();
        assert_eq!(t1_mixin.signature, "mixin_conflict");
        assert_eq!(t1_mixin.culprit_mod.as_deref(), Some("alpha"));
        assert_eq!(
            t1_mixin.mixin_target_class.as_deref(),
            Some("net.minecraft.world.Level")
        );

        let t2 = build_tier2_ai_bundle(dir.path(), None, 6000).unwrap();
        assert_eq!(t2.mixin_collisions.len(), 2);

        // 2. Watchdog tick hang
        let watchdog_log = "A single server tick took 60.00 seconds (should be max 0.05)\n\tat net.minecraft.server.MinecraftServer.tick(MinecraftServer.java:100)\n\tat com.example.beta.Main.heavyLoop(Main.java:88)\n";
        let t1_wd = analyze_log_text_tier1(dir.path(), "crash-watchdog.txt", watchdog_log);
        assert_eq!(t1_wd.signature, "watchdog_hang");
        assert_eq!(t1_wd.culprit_mod.as_deref(), Some("beta"));

        // 3. Missing dependency
        let dep_log = "[main/ERROR]: Mod resolution failed: alpha requires any version of corelib\n";
        let t1_dep = analyze_log_text_tier1(dir.path(), "latest.log", dep_log);
        assert_eq!(t1_dep.signature, "missing_dependency");

        // 4. KubeJS script syntax error + file slice
        fs::create_dir_all(dir.path().join("kubejs/server_scripts")).unwrap();
        fs::write(
            dir.path().join("kubejs/server_scripts/broken.js"),
            "ServerEvents.recipes(e => {\n  e.shaped(\n});\n",
        )
        .unwrap();
        let kjs_log = "Error in kubejs/server_scripts/broken.js:2 - SyntaxError: unexpected token\n";
        fs::write(dir.path().join("logs_kjs.txt"), kjs_log).unwrap();
        let t2_kjs = build_tier2_ai_bundle(dir.path(), Some("logs_kjs.txt"), 500).unwrap();
        assert_eq!(t2_kjs.tier1_summary.signature, "kubejs_script_error");
        assert_eq!(
            t2_kjs.tier1_summary.implicated_file.as_deref(),
            Some("kubejs/server_scripts/broken.js")
        );
        assert_eq!(t2_kjs.tier1_summary.implicated_line, Some(2));
        assert_eq!(t2_kjs.relevant_file_slices.len(), 1);
    }
}
