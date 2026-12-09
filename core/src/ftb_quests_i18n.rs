use crate::error::{CoreError, Result};
use crate::manifest::PackManifest;
use crate::snapshot::create_snapshot;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedQuestString {
    pub file_path: String,
    pub key: String,
    pub original: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocaleCoverageEntry {
    pub locale: String,
    pub file_path: String,
    pub translated_count: usize,
    pub total_keys: usize,
    pub missing_count: usize,
    pub coverage_pct: f64,
    pub missing_keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuestI18nPreview {
    pub has_ftb_quests: bool,
    pub target_lang_path: String,
    pub use_native_snbt: bool,
    pub files_scanned: usize,
    pub total_extractable: usize,
    pub samples: Vec<ExtractedQuestString>,
    pub coverage: Vec<LocaleCoverageEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuestI18nExtractResult {
    pub files_updated: usize,
    pub keys_extracted: usize,
    pub lang_file_written: String,
    pub coverage: Vec<LocaleCoverageEntry>,
}

fn should_use_native_snbt_lang(workspace_dir: &Path) -> bool {
    if workspace_dir.join("config/ftbquests/quests/lang").is_dir() {
        return true;
    }
    let Ok(manifest) = PackManifest::load(workspace_dir) else {
        return true;
    };
    let mut parts = manifest
        .mc_version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u32>().ok());
    let major = parts.next().unwrap_or(1);
    let minor = parts.next().unwrap_or(21);
    let patch = parts.next().unwrap_or(0);
    major > 1 || minor > 20 || (minor == 20 && patch >= 4)
}

fn lang_dir_and_en_path(workspace_dir: &Path) -> (PathBuf, String, bool) {
    let use_snbt = should_use_native_snbt_lang(workspace_dir);
    if use_snbt {
        (
            workspace_dir.join("config/ftbquests/quests/lang"),
            "config/ftbquests/quests/lang/en_us.snbt".to_string(),
            true,
        )
    } else {
        (
            workspace_dir.join("kubejs/assets/kubejs/lang"),
            "kubejs/assets/kubejs/lang/en_us.json".to_string(),
            false,
        )
    }
}

fn collect_snbt_targets(workspace_dir: &Path) -> Vec<(PathBuf, String, String)> {
    let quests_root = workspace_dir.join("config/ftbquests/quests");
    let mut out = Vec::new();
    if !quests_root.is_dir() {
        return out;
    }

    let groups = quests_root.join("chapter_groups.snbt");
    if groups.is_file() {
        out.push((
            groups,
            "config/ftbquests/quests/chapter_groups.snbt".to_string(),
            "group".to_string(),
        ));
    }

    for (sub, prefix) in [("chapters", "chapter"), ("reward_tables", "reward_table")] {
        let dir = quests_root.join(sub);
        if let Ok(entries) = fs::read_dir(&dir) {
            let mut paths: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("snbt"))
                })
                .collect();
            paths.sort();
            for p in paths {
                let stem = p
                    .file_stem()
                    .map(|s| sanitize_key_part(&s.to_string_lossy()))
                    .unwrap_or_else(|| "unknown".to_string());
                let rel = p
                    .strip_prefix(workspace_dir)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((p, rel, format!("{prefix}.{stem}")));
            }
        }
    }
    out
}

fn sanitize_key_part(s: &str) -> String {
    let clean: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    clean.trim_matches('_').to_string()
}

fn is_already_translation_key(val: &str) -> bool {
    let t = val.trim();
    t.starts_with('{') && t.ends_with('}') && t.len() >= 3 && !t.contains(' ')
}

fn is_extractable_human_text(val: &str) -> bool {
    let t = val.trim();
    if t.is_empty() || is_already_translation_key(t) {
        return false;
    }
    // Skip pure formatting/blank markers or image directives
    if t.starts_with("{image:") {
        return false;
    }
    t.chars().any(|c| c.is_alphabetic())
}

fn extract_quoted_value(after_colon: &str) -> Option<(&str, &str, &str)> {
    let trimmed_start = after_colon.trim_start();
    let leading_ws_len = after_colon.len() - trimmed_start.len();
    if !trimmed_start.starts_with('"') {
        return None;
    }
    let bytes = trimmed_start.as_bytes();
    let mut i = 1;
    let mut escaped = false;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if b == b'"' {
            let inner = &trimmed_start[1..i];
            let suffix = &trimmed_start[i + 1..];
            return Some((&after_colon[..leading_ws_len], inner, suffix));
        }
        i += 1;
    }
    None
}

fn unescape_snbt_str(s: &str) -> String {
    s.replace("\\\"", "\"").replace("\\\\", "\\")
}

fn escape_snbt_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Process a single SNBT file, returning `(rewritten_content, extracted_items)`.
fn process_snbt_file(
    rel_path: &str,
    scope_prefix: &str,
    raw: &str,
) -> (String, Vec<ExtractedQuestString>) {
    let mut out_lines: Vec<String> = Vec::new();
    let mut extracted: Vec<ExtractedQuestString> = Vec::new();
    let mut current_id = "root".to_string();
    let mut in_description_array = false;
    let mut desc_index = 0usize;

    for line in raw.lines() {
        let trimmed = line.trim();

        // Track nearest `id: "HEXID"` inside a quest / group / table block
        if let Some(rest) = trimmed.strip_prefix("id:") {
            if let Some((_, inner, _)) = extract_quoted_value(rest) {
                let clean = sanitize_key_part(inner);
                if !clean.is_empty() {
                    current_id = clean;
                    desc_index = 0;
                }
            }
        }

        if in_description_array {
            if trimmed.starts_with(']') {
                in_description_array = false;
                out_lines.push(line.to_string());
                continue;
            }
            if let Some((ws, inner, suffix)) = extract_quoted_value(line) {
                let unescaped = unescape_snbt_str(inner);
                if is_extractable_human_text(&unescaped) {
                    desc_index += 1;
                    let key = format!("quest.{scope_prefix}.{current_id}.desc.{desc_index}");
                    extracted.push(ExtractedQuestString {
                        file_path: rel_path.to_string(),
                        key: key.clone(),
                        original: unescaped,
                    });
                    out_lines.push(format!("{ws}\"{{{key}}}\"{suffix}"));
                    continue;
                }
            }
            out_lines.push(line.to_string());
            continue;
        }

        // Single-line `title: "..."` or `subtitle: "..."`
        let mut handled = false;
        for field in ["title", "subtitle"] {
            let prefix = format!("{field}:");
            if let Some(pos) = line.find(&prefix) {
                if line[..pos].trim().is_empty() {
                    let before = &line[..pos + prefix.len()];
                    let after = &line[pos + prefix.len()..];
                    if let Some((ws, inner, suffix)) = extract_quoted_value(after) {
                        let unescaped = unescape_snbt_str(inner);
                        if is_extractable_human_text(&unescaped) {
                            let key = format!("quest.{scope_prefix}.{current_id}.{field}");
                            extracted.push(ExtractedQuestString {
                                file_path: rel_path.to_string(),
                                key: key.clone(),
                                original: unescaped,
                            });
                            out_lines.push(format!("{before}{ws}\"{{{key}}}\"{suffix}"));
                            handled = true;
                            break;
                        }
                    }
                }
            }
        }
        if handled {
            continue;
        }

        // Single-line `description: ["Hello"]` or multi-line `description: [`
        if let Some(pos) = line.find("description:") {
            if line[..pos].trim().is_empty() {
                let after = line[pos + "description:".len()..].trim();
                if after == "[" {
                    in_description_array = true;
                    desc_index = 0;
                    out_lines.push(line.to_string());
                    continue;
                } else if after.starts_with('[') && after.ends_with(']') {
                    let inner_arr = &after[1..after.len() - 1];
                    if let Some((_, inner, _)) = extract_quoted_value(inner_arr) {
                        let unescaped = unescape_snbt_str(inner);
                        if is_extractable_human_text(&unescaped) {
                            desc_index += 1;
                            let key =
                                format!("quest.{scope_prefix}.{current_id}.desc.{desc_index}");
                            extracted.push(ExtractedQuestString {
                                file_path: rel_path.to_string(),
                                key: key.clone(),
                                original: unescaped,
                            });
                            let indent = &line[..pos];
                            out_lines.push(format!("{indent}description: [\"{{{key}}}\"]"));
                            continue;
                        }
                    }
                }
            }
        }

        out_lines.push(line.to_string());
    }

    let mut rewritten = out_lines.join("\n");
    if raw.ends_with('\n') {
        rewritten.push('\n');
    }
    (rewritten, extracted)
}

fn load_lang_map(path: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return map;
    };
    let is_json = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if is_json {
        if let Ok(serde_json::Value::Object(obj)) = serde_json::from_str(&raw) {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    map.insert(k, s.to_string());
                }
            }
        }
    } else {
        // Parse FTB Quests `.snbt` flat key/value lang file (`key: "value"` or `"key": "value"`)
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed == "{" || trimmed == "}" || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k_raw, rest)) = trimmed.split_once(':') {
                let k = k_raw.trim().trim_matches('"').to_string();
                if let Some((_, inner, _)) = extract_quoted_value(rest) {
                    map.insert(k, unescape_snbt_str(inner));
                }
            }
        }
    }
    map
}

fn write_lang_map(path: &Path, use_snbt: bool, map: &BTreeMap<String, String>) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if use_snbt {
        let mut out = String::from("{\n");
        for (k, v) in map {
            out.push_str(&format!("\t\"{k}\": \"{}\"\n", escape_snbt_str(v)));
        }
        out.push_str("}\n");
        fs::write(path, out)?;
    } else {
        fs::write(path, serde_json::to_string_pretty(map)?)?;
    }
    Ok(())
}

/// Compute Translation Coverage Matrix across all locale files (`*.json` / `*.snbt`) in the lang directory.
pub fn compute_locale_coverage(
    workspace_dir: &Path,
    lang_dir: &Path,
    en_keys: &BTreeMap<String, String>,
) -> Vec<LocaleCoverageEntry> {
    let mut coverage = Vec::new();
    let total_keys = en_keys.len();
    let Ok(entries) = fs::read_dir(lang_dir) else {
        return coverage;
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("json") || e.eq_ignore_ascii_case("snbt"))
        })
        .collect();
    files.sort();

    for p in files {
        let locale = p
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let rel = p
            .strip_prefix(workspace_dir)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        let loc_map = load_lang_map(&p);
        let mut missing_keys = Vec::new();
        let mut translated_count = 0usize;
        for k in en_keys.keys() {
            if loc_map.get(k).is_some_and(|v| !v.trim().is_empty()) {
                translated_count += 1;
            } else {
                missing_keys.push(k.clone());
            }
        }
        let missing_count = missing_keys.len();
        let coverage_pct = if total_keys == 0 {
            100.0
        } else {
            ((translated_count as f64 / total_keys as f64) * 1000.0).round() / 10.0
        };
        coverage.push(LocaleCoverageEntry {
            locale,
            file_path: rel,
            translated_count,
            total_keys,
            missing_count,
            coverage_pct,
            missing_keys,
        });
    }
    coverage
}

/// Dry-run preview of FTB Quests `.snbt` hardcoded strings and locale coverage matrix.
pub fn preview_ftb_quests_i18n(workspace_dir: &Path) -> Result<QuestI18nPreview> {
    let targets = collect_snbt_targets(workspace_dir);
    let (lang_dir, target_lang_path, use_native_snbt) = lang_dir_and_en_path(workspace_dir);
    let has_ftb_quests = workspace_dir.join("config/ftbquests/quests").is_dir();

    let mut all_extracted = Vec::new();
    for (path, rel, scope) in &targets {
        if let Ok(raw) = fs::read_to_string(path) {
            let (_, items) = process_snbt_file(rel, scope, &raw);
            all_extracted.extend(items);
        }
    }

    let mut en_keys = load_lang_map(&workspace_dir.join(&target_lang_path));
    for item in &all_extracted {
        en_keys
            .entry(item.key.clone())
            .or_insert_with(|| item.original.clone());
    }
    let coverage = compute_locale_coverage(workspace_dir, &lang_dir, &en_keys);
    let total_extractable = all_extracted.len();

    Ok(QuestI18nPreview {
        has_ftb_quests,
        target_lang_path,
        use_native_snbt,
        files_scanned: targets.len(),
        total_extractable,
        samples: all_extracted.into_iter().take(40).collect(),
        coverage,
    })
}

/// 1-click extraction: creates a pre-edit snapshot (unless `skip_snapshot == true`),
/// rewrites `.snbt` files to `{key}` placeholders, and writes/merges `en_us.json` or `en_us.snbt`.
pub fn extract_ftb_quests_i18n(
    workspace_dir: &Path,
    skip_snapshot: bool,
) -> Result<QuestI18nExtractResult> {
    let targets = collect_snbt_targets(workspace_dir);
    if targets.is_empty() {
        return Err(CoreError::Other(
            "No FTB Quests `.snbt` files found under `config/ftbquests/quests/`.".to_string(),
        ));
    }

    if !skip_snapshot {
        let _ = create_snapshot(workspace_dir, "pre_ftb_quests_i18n");
    }

    let (lang_dir, target_lang_path, use_native_snbt) = lang_dir_and_en_path(workspace_dir);
    let lang_full = workspace_dir.join(&target_lang_path);
    let mut lang_map = load_lang_map(&lang_full);

    let mut files_updated = 0usize;
    let mut keys_extracted = 0usize;

    for (path, rel, scope) in &targets {
        let raw = fs::read_to_string(path)?;
        let (rewritten, items) = process_snbt_file(rel, scope, &raw);
        if !items.is_empty() {
            fs::write(path, rewritten)?;
            files_updated += 1;
            keys_extracted += items.len();
            for item in items {
                lang_map.insert(item.key, item.original);
            }
        }
    }

    write_lang_map(&lang_full, use_native_snbt, &lang_map)?;
    let coverage = compute_locale_coverage(workspace_dir, &lang_dir, &lang_map);

    Ok(QuestI18nExtractResult {
        files_updated,
        keys_extracted,
        lang_file_written: target_lang_path,
        coverage,
    })
}

/// Build a JSON string of missing keys (with their English source strings) for a given `locale`
/// so community translators can translate only what's missing.
pub fn export_missing_locale_json(workspace_dir: &Path, locale: &str) -> Result<String> {
    let (lang_dir, target_lang_path, _) = lang_dir_and_en_path(workspace_dir);
    let en_map = load_lang_map(&workspace_dir.join(&target_lang_path));
    if en_map.is_empty() {
        return Err(CoreError::Other(
            "English source lang file is empty; run Extract first.".to_string(),
        ));
    }
    let clean_loc = sanitize_key_part(locale);
    let loc_map = [
        lang_dir.join(format!("{clean_loc}.json")),
        lang_dir.join(format!("{clean_loc}.snbt")),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .map(|p| load_lang_map(&p))
    .unwrap_or_default();

    let mut missing = BTreeMap::new();
    for (k, en_val) in en_map {
        if !loc_map.get(&k).is_some_and(|v| !v.trim().is_empty()) {
            missing.insert(k, en_val);
        }
    }
    Ok(serde_json::to_string_pretty(&missing)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::init_pack;
    use crate::model::ModLoader;
    use crate::snapshot::list_snapshots;
    use tempfile::tempdir;

    #[test]
    fn extracts_ftb_quests_snbt_skips_existing_keys_and_computes_coverage() {
        let dir = tempdir().unwrap();
        init_pack(dir.path(), "QuestPack", "1.20.1", ModLoader::Forge).unwrap();
        let chap_dir = dir.path().join("config/ftbquests/quests/chapters");
        fs::create_dir_all(&chap_dir).unwrap();
        fs::write(
            chap_dir.join("getting_started.snbt"),
            r#"{
	id: "AAA111"
	title: "Getting Started"
	quests: [
		{
			id: "BBB222"
			title: "Craft a Pickaxe"
			subtitle: "{already.translated.sub}"
			description: [
				"Gather wood and stone."
				"Craft your first pickaxe!"
			]
		}
	]
}
"#,
        )
        .unwrap();

        // Existing partial Spanish locale
        let lang_dir = dir.path().join("kubejs/assets/kubejs/lang");
        fs::create_dir_all(&lang_dir).unwrap();
        fs::write(
            lang_dir.join("es_es.json"),
            r#"{"quest.chapter.getting_started.aaa111.title": "Primeros Pasos"}"#,
        )
        .unwrap();

        let preview = preview_ftb_quests_i18n(dir.path()).unwrap();
        assert!(preview.has_ftb_quests);
        assert!(!preview.use_native_snbt);
        assert_eq!(preview.total_extractable, 4); // chapter title, quest title, 2 desc lines (subtitle skipped!)

        let res = extract_ftb_quests_i18n(dir.path(), false).unwrap();
        assert_eq!(res.files_updated, 1);
        assert_eq!(res.keys_extracted, 4);
        assert_eq!(res.lang_file_written, "kubejs/assets/kubejs/lang/en_us.json");
        assert!(!list_snapshots(dir.path()).unwrap().is_empty());

        let rewritten = fs::read_to_string(chap_dir.join("getting_started.snbt")).unwrap();
        assert!(rewritten.contains("\"{quest.chapter.getting_started.bbb222.title}\""));
        assert!(rewritten.contains("\"{already.translated.sub}\""));

        let es = res.coverage.iter().find(|c| c.locale == "es_es").unwrap();
        assert_eq!(es.translated_count, 1);
        assert_eq!(es.missing_count, 3);
        assert_eq!(es.coverage_pct, 25.0);

        let missing_json = export_missing_locale_json(dir.path(), "es_es").unwrap();
        assert!(missing_json.contains("Craft a Pickaxe"));
        assert!(!missing_json.contains("Getting Started"));
    }
}
