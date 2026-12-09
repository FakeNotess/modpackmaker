use crate::cache_db::CacheIndex;
use crate::error::{CoreError, Result};
use crate::manifest::{sha256_hex, PackManifest};
use crate::model::ModLoader;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

/// Centralized Minecraft 1.20 vs. 1.21+ data directory & tag namespace resolver.
/// Never hardcode plural/singular data folders (`recipes` vs `recipe`) or `c:` vs `forge:`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McDataLayout {
    pub mc_version: String,
    pub is_1_21_plus: bool,
    pub pack_format: u32,
    pub recipe_dir: String,
    pub loot_table_dir: String,
    pub item_tags_dir: String,
    pub block_tags_dir: String,
    pub damage_type_tags_dir: String,
    pub common_tag_ns: String,
}

impl McDataLayout {
    pub fn for_version(mc_version: &str, loader: ModLoader) -> Self {
        let (major, minor, patch) = parse_mc_tuple(mc_version);
        let is_1_21_plus = major > 1 || minor >= 21;

        let pack_format = match (minor, patch) {
            (21, 4..) => 61,
            (21, 2..=3) => 57,
            (21, _) => 48,
            (20, 5..=6) => 41,
            (20, 3..=4) => 26,
            (20, 2) => 18,
            (20, _) => 15,
            (19, 4) => 12,
            (19, _) => 10,
            (18, 2..) => 9,
            (18, _) => 8,
            _ => 48,
        };

        let common_tag_ns = if is_1_21_plus {
            "c"
        } else {
            match loader {
                ModLoader::Fabric | ModLoader::Quilt => "c",
                ModLoader::Forge | ModLoader::NeoForge => "forge",
            }
        };

        Self {
            mc_version: mc_version.to_string(),
            is_1_21_plus,
            pack_format,
            recipe_dir: if is_1_21_plus { "recipe" } else { "recipes" }.to_string(),
            loot_table_dir: if is_1_21_plus { "loot_table" } else { "loot_tables" }.to_string(),
            item_tags_dir: if is_1_21_plus { "tags/item" } else { "tags/items" }.to_string(),
            block_tags_dir: if is_1_21_plus { "tags/block" } else { "tags/blocks" }.to_string(),
            damage_type_tags_dir: "tags/damage_type".to_string(),
            common_tag_ns: common_tag_ns.to_string(),
        }
    }
}

fn parse_mc_tuple(mc: &str) -> (u32, u32, u32) {
    let mut parts = mc
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u32>().ok());
    (
        parts.next().unwrap_or(1),
        parts.next().unwrap_or(21),
        parts.next().unwrap_or(0),
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexedDataEntry {
    pub source: String, // JAR filename or override folder label
    pub mod_id: String,
    pub category: String,
    pub resource_id: String,
    pub rel_path: String,
    pub summary: Value,
    pub is_override: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceJarIndex {
    pub layout: McDataLayout,
    pub scanned_jars: usize,
    pub cache_hits: usize,
    pub override_entries: usize,
    pub entries: Vec<IndexedDataEntry>,
}

/// Build or load the unified SHA-256-cached JAR index for `workspace_dir`,
/// merging live workspace overrides (`kubejs/data`, `datapacks`, `config/paxi`, `config/openloader`).
pub fn index_workspace_data(
    workspace_dir: &Path,
    cache_override: Option<&CacheIndex>,
) -> Result<WorkspaceJarIndex> {
    let manifest = PackManifest::load(workspace_dir).ok();
    let mc_version = manifest
        .as_ref()
        .map(|m| m.mc_version.as_str())
        .unwrap_or("1.21.1");
    let loader = manifest
        .as_ref()
        .map(|m| m.loader)
        .unwrap_or(ModLoader::Fabric);
    let layout = McDataLayout::for_version(mc_version, loader);

    let owned_cache = if cache_override.is_none() {
        CacheIndex::open_default()
    } else {
        None
    };
    let cache = cache_override.or(owned_cache.as_ref());

    let mut entries = Vec::new();
    let mut scanned_jars = 0usize;
    let mut cache_hits = 0usize;

    // 1. Scan enabled `mods/*.jar` using SHA-256 SQLite cache
    let mods_dir = workspace_dir.join("mods");
    if let Ok(read_dir) = fs::read_dir(&mods_dir) {
        let mut jar_paths: Vec<_> = read_dir
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("jar"))
            })
            .collect();
        jar_paths.sort();

        for jar_path in jar_paths {
            let jar_name = jar_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let Ok(bytes) = fs::read(&jar_path) else {
                continue;
            };
            let sha = sha256_hex(&bytes);
            scanned_jars += 1;

            if let Some(idx) = cache {
                if idx.is_jar_indexed(&sha) {
                    cache_hits += 1;
                    let mod_id = idx
                        .get_jar_mod_id(&sha)
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| jar_name.trim_end_matches(".jar").to_string());
                    if let Ok(rows) = idx.load_jar_entries(&sha, None) {
                        for (category, resource_id, rel_path, summary_json) in rows {
                            let summary =
                                serde_json::from_str(&summary_json).unwrap_or(Value::Null);
                            entries.push(IndexedDataEntry {
                                source: jar_name.clone(),
                                mod_id: mod_id.clone(),
                                category,
                                resource_id,
                                rel_path,
                                summary,
                                is_override: false,
                            });
                        }
                    }
                    continue;
                }
            }

            let (mod_id, is_mcreator, raw_rows) = scan_single_jar(&jar_path, &jar_name);
            if let Some(idx) = cache {
                let _ = idx.save_jar_index(
                    &sha,
                    if layout.is_1_21_plus { "1.21+" } else { "1.20" },
                    is_mcreator,
                    &mod_id,
                    &raw_rows,
                );
            }
            for (category, resource_id, rel_path, summary_json) in raw_rows {
                let summary = serde_json::from_str(&summary_json).unwrap_or(Value::Null);
                entries.push(IndexedDataEntry {
                    source: jar_name.clone(),
                    mod_id: mod_id.clone(),
                    category,
                    resource_id,
                    rel_path,
                    summary,
                    is_override: false,
                });
            }
        }
    }

    // 2. Scan live workspace overrides on demand
    let mut override_entries = 0usize;
    let override_roots = [
        workspace_dir.join("kubejs").join("data"),
        workspace_dir.join("config").join("openloader").join("data"),
    ];
    for root in override_roots {
        if root.is_dir() {
            let label = root
                .strip_prefix(workspace_dir)
                .unwrap_or(&root)
                .to_string_lossy()
                .replace('\\', "/");
            override_entries += scan_override_data_dir(&root, &root, &label, &mut entries);
        }
    }
    for dp_parent in [
        workspace_dir.join("datapacks"),
        workspace_dir.join("config").join("paxi").join("datapacks"),
    ] {
        if let Ok(packs) = fs::read_dir(&dp_parent) {
            for pack in packs.flatten() {
                let p = pack.path();
                if p.is_dir() && p.join("data").is_dir() {
                    let data_dir = p.join("data");
                    let label = p
                        .strip_prefix(workspace_dir)
                        .unwrap_or(&p)
                        .to_string_lossy()
                        .replace('\\', "/");
                    override_entries +=
                        scan_override_data_dir(&data_dir, &data_dir, &label, &mut entries);
                }
            }
        }
    }

    Ok(WorkspaceJarIndex {
        layout,
        scanned_jars,
        cache_hits,
        override_entries,
        entries,
    })
}

/// Read the raw text/JSON of an entry inside `mods/<jar_name>` (or workspace override path)
/// for the Raw Datapack Explorer preview and override scaffolding.
pub fn read_indexed_entry_raw(
    workspace_dir: &Path,
    source: &str,
    rel_path: &str,
    is_override: bool,
) -> Result<String> {
    if source.contains("..") || rel_path.contains("..") {
        return Err(CoreError::Other("Invalid path.".to_string()));
    }
    if is_override {
        let base = workspace_dir.join(source);
        let candidate = if base.join(rel_path).is_file() {
            base.join(rel_path)
        } else {
            let stripped = rel_path.strip_prefix("data/").unwrap_or(rel_path);
            base.join(stripped)
        };
        return Ok(fs::read_to_string(candidate)?);
    }

    let jar_path = workspace_dir.join("mods").join(source);
    let file = fs::File::open(&jar_path)?;
    let mut zip = ZipArchive::new(file)
        .map_err(|e| CoreError::Other(format!("Could not open JAR {source}: {e}")))?;
    let mut entry = zip
        .by_name(rel_path)
        .map_err(|e| CoreError::Other(format!("Entry {rel_path} not found in {source}: {e}")))?;
    let mut raw = String::new();
    entry.read_to_string(&mut raw)?;
    Ok(raw)
}

/// Check if a JAR contains `worldgen/` or `dimension/` data entries (used by `sync.rs` removal guard).
pub fn jar_contains_worldgen_or_dimension(jar_path: &Path) -> bool {
    let Ok(file) = fs::File::open(jar_path) else {
        return false;
    };
    let Ok(mut zip) = ZipArchive::new(file) else {
        return false;
    };
    for i in 0..zip.len() {
        if let Ok(entry) = zip.by_index(i) {
            let n = entry.name().to_ascii_lowercase();
            if n.starts_with("data/")
                && (n.contains("/worldgen/")
                    || n.contains("/dimension/")
                    || n.contains("/dimension_type/"))
            {
                return true;
            }
        }
    }
    false
}

type JarDataRow = (String, String, String, String);

fn scan_single_jar(jar_path: &Path, jar_name: &str) -> (String, bool, Vec<JarDataRow>) {
    let mut mod_id = jar_name.trim_end_matches(".jar").to_string();
    let mut is_mcreator = false;
    let mut rows = Vec::new();

    let Ok(file) = fs::File::open(jar_path) else {
        return (mod_id, is_mcreator, rows);
    };
    let Ok(mut zip) = ZipArchive::new(file) else {
        return (mod_id, is_mcreator, rows);
    };

    let fabric_raw: Option<String> = zip.by_name("fabric.mod.json").ok().and_then(|mut f| {
        let mut s = String::new();
        f.read_to_string(&mut s).ok().map(|_| s)
    });

    if let Some(s) = fabric_raw {
        if s.to_ascii_lowercase().contains("mcreator") {
            is_mcreator = true;
        }
        if let Ok(v) = serde_json::from_str::<Value>(&s) {
            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                mod_id = id.to_ascii_lowercase();
            }
        }
    } else {
        for toml_path in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
            let toml_raw: Option<String> = zip.by_name(toml_path).ok().and_then(|mut f| {
                let mut s = String::new();
                f.read_to_string(&mut s).ok().map(|_| s)
            });
            if let Some(s) = toml_raw {
                if s.to_ascii_lowercase().contains("mcreator") {
                    is_mcreator = true;
                }
                if let Ok(v) = toml::from_str::<toml::Value>(&s) {
                    if let Some(id) = v
                        .get("mods")
                        .and_then(|m| m.as_array())
                        .and_then(|arr| arr.first())
                        .and_then(|m| m.get("modId"))
                        .and_then(|x| x.as_str())
                    {
                        mod_id = id.to_ascii_lowercase();
                    }
                }
                break;
            }
        }
    }

    for i in 0..zip.len() {
        let Ok(mut entry) = zip.by_index(i) else {
            continue;
        };
        let name = entry.name().to_string();
        let lower = name.to_ascii_lowercase();
        if lower.starts_with("net/mcreator/") {
            is_mcreator = true;
        }
        if !lower.ends_with(".json") {
            continue;
        }
        let Some((category, resource_id)) = classify_archive_json_path(&name) else {
            continue;
        };
        let mut raw = String::new();
        if entry.read_to_string(&mut raw).is_err() {
            continue;
        }
        let summary = summarize_json_entry(category, &raw);
        rows.push((
            category.to_string(),
            resource_id,
            name,
            summary.to_string(),
        ));
    }

    (mod_id, is_mcreator, rows)
}

fn scan_override_data_dir(
    data_root: &Path,
    dir: &Path,
    source_label: &str,
    out: &mut Vec<IndexedDataEntry>,
) -> usize {
    let mut count = 0usize;
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            count += scan_override_data_dir(data_root, &p, source_label, out);
        } else if p.is_file() {
            let rel_under_data = p
                .strip_prefix(data_root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            let full_rel = format!("data/{rel_under_data}");
            if let Some((category, resource_id)) = classify_archive_json_path(&full_rel) {
                if let Ok(raw) = fs::read_to_string(&p) {
                    let summary = summarize_json_entry(category, &raw);
                    out.push(IndexedDataEntry {
                        source: source_label.to_string(),
                        mod_id: "override".to_string(),
                        category: category.to_string(),
                        resource_id,
                        rel_path: full_rel,
                        summary,
                        is_override: true,
                    });
                    count += 1;
                }
            }
        }
    }
    count
}

/// Classify a `data/<ns>/...` or `assets/<ns>/models/item/...` JSON path into `(category, resource_id)`.
pub fn classify_archive_json_path(path: &str) -> Option<(&'static str, String)> {
    let norm = path.replace('\\', "/");
    if let Some(rest) = norm.strip_prefix("data/") {
        let (ns, sub) = rest.split_once('/')?;
        let trimmed = sub.strip_suffix(".json")?;
        let mappings: &[(&str, &str)] = &[
            ("recipe/", "recipe"),
            ("recipes/", "recipe"),
            ("tags/item/", "tag_item"),
            ("tags/items/", "tag_item"),
            ("tags/block/", "tag_block"),
            ("tags/blocks/", "tag_block"),
            ("tags/damage_type/", "tag_damage_type"),
            ("worldgen/structure_set/", "structure_set"),
            ("worldgen/placed_feature/", "placed_feature"),
            ("loot_table/", "loot_table"),
            ("loot_tables/", "loot_table"),
            ("damage_type/", "damage_type"),
        ];
        for (prefix, cat) in mappings {
            if let Some(id_part) = trimmed.strip_prefix(prefix) {
                return Some((*cat, format!("{ns}:{id_part}")));
            }
        }
    } else if let Some(rest) = norm.strip_prefix("assets/") {
        let (ns, sub) = rest.split_once('/')?;
        if let Some(id_part) = sub
            .strip_prefix("models/item/")
            .and_then(|s| s.strip_suffix(".json"))
        {
            return Some(("item_model", format!("{ns}:{id_part}")));
        }
    }
    None
}

fn summarize_json_entry(category: &str, raw: &str) -> Value {
    let Ok(val) = serde_json::from_str::<Value>(raw) else {
        return json!({});
    };
    match category {
        "recipe" => {
            let rtype = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let result = val
                .get("result")
                .and_then(|r| {
                    r.as_str()
                        .or_else(|| r.get("id").and_then(|x| x.as_str()))
                        .or_else(|| r.get("item").and_then(|x| x.as_str()))
                })
                .unwrap_or("");
            let pattern = val.get("pattern").cloned().unwrap_or(Value::Null);
            let key = val.get("key").cloned().unwrap_or(Value::Null);
            let ingredients = val
                .get("ingredients")
                .or_else(|| val.get("ingredient"))
                .cloned()
                .unwrap_or(Value::Null);
            json!({
                "type": rtype,
                "result": result,
                "pattern": pattern,
                "key": key,
                "ingredients": ingredients
            })
        }
        "tag_item" | "tag_block" | "tag_damage_type" => {
            let values: Vec<String> = val
                .get("values")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|e| {
                            e.as_str()
                                .or_else(|| e.get("id").and_then(|x| x.as_str()))
                                .map(ToString::to_string)
                        })
                        .collect()
                })
                .unwrap_or_default();
            let replace = val.get("replace").and_then(|v| v.as_bool()).unwrap_or(false);
            json!({ "replace": replace, "values": values })
        }
        "structure_set" => {
            let placement = val.get("placement");
            let salt = placement.and_then(|p| p.get("salt")).and_then(|v| v.as_i64());
            let spacing = placement
                .and_then(|p| p.get("spacing"))
                .and_then(|v| v.as_i64());
            let separation = placement
                .and_then(|p| p.get("separation"))
                .and_then(|v| v.as_i64());
            let structures: Vec<String> = val
                .get("structures")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| s.get("structure").and_then(|x| x.as_str()).map(ToString::to_string))
                        .collect()
                })
                .unwrap_or_default();
            json!({
                "salt": salt,
                "spacing": spacing,
                "separation": separation,
                "structures": structures
            })
        }
        "placed_feature" => {
            let feature = val.get("feature").and_then(|v| v.as_str()).unwrap_or("");
            let placement_count = val
                .get("placement")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            json!({ "feature": feature, "placement_count": placement_count })
        }
        "loot_table" => {
            let mut drops = Vec::new();
            if let Some(pools) = val.get("pools").and_then(|v| v.as_array()) {
                for (pool_idx, pool) in pools.iter().enumerate() {
                    let rolls = pool.get("rolls").cloned().unwrap_or(json!(1));
                    if let Some(entries) = pool.get("entries").and_then(|v| v.as_array()) {
                        for entry in entries {
                            if let Some(item_name) = entry.get("name").and_then(|v| v.as_str()) {
                                let weight = entry.get("weight").and_then(|v| v.as_i64()).unwrap_or(1);
                                drops.push(json!({
                                    "pool": pool_idx,
                                    "item": item_name,
                                    "weight": weight,
                                    "rolls": rolls
                                }));
                            }
                        }
                    }
                }
            }
            json!({ "drops": drops })
        }
        "damage_type" => {
            json!({
                "message_id": val.get("message_id").and_then(|v| v.as_str()).unwrap_or(""),
                "scaling": val.get("scaling").and_then(|v| v.as_str()).unwrap_or("when_caused_by_living_non_player"),
                "exhaustion": val.get("exhaustion").and_then(|v| v.as_f64()).unwrap_or(0.0),
                "effects": val.get("effects").and_then(|v| v.as_str())
            })
        }
        "item_model" => {
            let parent = val.get("parent").and_then(|v| v.as_str()).unwrap_or("");
            json!({ "parent": parent })
        }
        _ => json!({}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::init_pack;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;

    #[test]
    fn mc_data_layout_resolves_1_20_vs_1_21_paths_and_tags() {
        let l20 = McDataLayout::for_version("1.20.1", ModLoader::Forge);
        assert!(!l20.is_1_21_plus);
        assert_eq!(l20.recipe_dir, "recipes");
        assert_eq!(l20.loot_table_dir, "loot_tables");
        assert_eq!(l20.item_tags_dir, "tags/items");
        assert_eq!(l20.common_tag_ns, "forge");
        assert_eq!(l20.pack_format, 15);

        let l21 = McDataLayout::for_version("1.21.1", ModLoader::NeoForge);
        assert!(l21.is_1_21_plus);
        assert_eq!(l21.recipe_dir, "recipe");
        assert_eq!(l21.loot_table_dir, "loot_table");
        assert_eq!(l21.item_tags_dir, "tags/item");
        assert_eq!(l21.common_tag_ns, "c");
        assert_eq!(l21.pack_format, 48);
    }

    #[test]
    fn shared_jar_indexer_caches_by_sha256_and_extracts_categories() {
        let dir = tempdir().unwrap();
        let cache_dir = tempdir().unwrap();
        init_pack(dir.path(), "IdxPack", "1.21.1", ModLoader::Fabric).unwrap();
        let mods = dir.path().join("mods");
        fs::create_dir_all(&mods).unwrap();

        let jar_path = mods.join("sample.jar");
        {
            let f = fs::File::create(&jar_path).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            z.start_file("fabric.mod.json", opts).unwrap();
            z.write_all(br#"{"id":"samplemod"}"#).unwrap();
            z.start_file("data/c/tags/item/ingots/tin.json", opts).unwrap();
            z.write_all(br#"{"values":["samplemod:tin_ingot"]}"#).unwrap();
            z.start_file("data/samplemod/worldgen/structure_set/ruins.json", opts)
                .unwrap();
            z.write_all(
                br#"{"structures":[{"structure":"samplemod:ruins","weight":1}],"placement":{"type":"minecraft:random_spread","salt":12345,"spacing":24,"separation":8}}"#,
            )
            .unwrap();
            z.start_file("data/samplemod/loot_table/chests/ruins.json", opts)
                .unwrap();
            z.write_all(
                br#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:diamond","weight":5}]}]}"#,
            )
            .unwrap();
            z.finish().unwrap();
        }

        assert!(jar_contains_worldgen_or_dimension(&jar_path));

        let cache = CacheIndex::open_in(cache_dir.path()).unwrap();
        let first = index_workspace_data(dir.path(), Some(&cache)).unwrap();
        assert_eq!(first.scanned_jars, 1);
        assert_eq!(first.cache_hits, 0);
        assert_eq!(first.entries.len(), 3);

        // Second run must hit SQLite cache
        let second = index_workspace_data(dir.path(), Some(&cache)).unwrap();
        assert_eq!(second.scanned_jars, 1);
        assert_eq!(second.cache_hits, 1);
        assert_eq!(second.entries.len(), 3);
    }
}
