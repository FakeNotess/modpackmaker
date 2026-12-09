use crate::error::{CoreError, Result};
use crate::jar_index::{
    find_local_vanilla_jar, index_workspace_data, index_workspace_data_with_vanilla,
    read_indexed_entry_raw, McDataLayout, WorkspaceJarIndex,
};
use crate::manifest::PackManifest;
use crate::model::ModLoader;
use crate::patch_writer::{
    append_managed_kubejs_block, apply_managed_patch, managed_datapack_rel_path, PatchPreview,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

// ============================================================================
// Shared Report Data Structures (6 Lenses)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeSummary {
    pub id: String,
    pub recipe_type: String,
    pub result: String,
    pub source: String,
    pub mod_id: String,
    pub rel_path: String,
    pub is_override: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeCollision {
    pub signature: String,
    pub recipe_ids: Vec<String>,
    pub outputs: Vec<String>,
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialUnifyGroup {
    pub material: String,
    pub tag_id: String,
    pub items: Vec<String>,
    pub mods: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeLensData {
    pub total_recipes: usize,
    pub items: Vec<RecipeSummary>,
    pub collisions: Vec<RecipeCollision>,
    pub unification_groups: Vec<MaterialUnifyGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagSummary {
    pub category: String,
    pub tag_id: String,
    pub values: Vec<String>,
    pub sources: Vec<String>,
    pub has_override: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructureSetInfo {
    pub id: String,
    pub source: String,
    pub rel_path: String,
    pub is_override: bool,
    pub salt: Option<i64>,
    pub spacing: Option<i64>,
    pub separation: Option<i64>,
    pub structures: Vec<String>,
    pub duplicate_salt: bool,
    pub crowded_warning: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlacedFeatureInfo {
    pub id: String,
    pub mod_id: String,
    pub source: String,
    pub rel_path: String,
    pub is_override: bool,
    pub feature: String,
    pub placement_count: usize,
    pub is_ore_like: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldgenLensData {
    pub structure_sets: Vec<StructureSetInfo>,
    pub placed_features: Vec<PlacedFeatureInfo>,
    pub duplicate_salt_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LootDropEntry {
    pub pool: usize,
    pub item: String,
    pub weight: i64,
    pub rolls: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LootTableSummary {
    pub id: String,
    pub mod_id: String,
    pub table_kind: String,
    pub source: String,
    pub rel_path: String,
    pub is_override: bool,
    pub drops: Vec<LootDropEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpgGearEntry {
    pub item_id: String,
    pub display_name: String,
    pub mod_id: String,
    pub kind: String,
    pub attack_damage: Option<f64>,
    pub attack_speed: Option<f64>,
    pub dps: Option<f64>,
    pub armor: Option<f64>,
    pub toughness: Option<f64>,
    pub durability: Option<u32>,
    pub z_score: Option<f64>,
    pub pct_vs_netherite: Option<f64>,
    pub outlier_level: String, // "normal" | "high" | "extreme"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamageFamilyOverlap {
    pub family: String,
    pub damage_type_ids: Vec<String>,
    pub mod_count: usize,
    pub overlap_warning: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamageTypeSummary {
    pub id: String,
    pub mod_id: String,
    pub source: String,
    pub family: String,
    pub scaling: String,
    pub exhaustion: f64,
    pub effects: Option<String>,
    pub rel_path: String,
    pub is_override: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpgBalanceLensData {
    pub gear: Vec<RpgGearEntry>,
    pub damage_types: Vec<DamageTypeSummary>,
    pub damage_families: Vec<DamageFamilyOverlap>,
    pub outlier_count: usize,
    pub overlapping_families: usize,
    pub has_runtime_dump: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawDatapackNode {
    pub source: String,
    pub mod_id: String,
    pub category: String,
    pub resource_id: String,
    pub rel_path: String,
    pub is_override: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TweakerReport {
    pub layout: McDataLayout,
    pub scanned_jars: usize,
    pub cache_hits: usize,
    pub override_entries: usize,
    pub vanilla_indexed: bool,
    pub recipes: RecipeLensData,
    pub tags: Vec<TagSummary>,
    pub worldgen: WorldgenLensData,
    pub loot_tables: Vec<LootTableSummary>,
    pub rpg: RpgBalanceLensData,
    pub raw_entries: Vec<RawDatapackNode>,
}

// ============================================================================
// Unified 6-Lens Scanner (backed by SHA-256 cached `jar_index`)
// ============================================================================

/// Scan workspace mod JARs and live overrides (isolated mode without host base Minecraft lookup).
pub fn scan_tweaker_workbench(workspace_dir: &Path) -> Result<TweakerReport> {
    let idx = index_workspace_data(workspace_dir, None)?;
    Ok(build_report_from_index(workspace_dir, idx))
}

/// Scan workspace mod JARs, live overrides, AND base Minecraft (`data/minecraft/*`, `assets/minecraft/*`).
pub fn scan_tweaker_workbench_with_base(workspace_dir: &Path) -> Result<TweakerReport> {
    let mc_version = PackManifest::load(workspace_dir)
        .map(|m| m.mc_version)
        .unwrap_or_else(|_| "1.21.1".to_string());
    let vanilla_jar = find_local_vanilla_jar(&mc_version);
    let idx = index_workspace_data_with_vanilla(workspace_dir, None, vanilla_jar.as_deref())?;
    Ok(build_report_from_index(workspace_dir, idx))
}

pub fn build_report_from_index(workspace_dir: &Path, idx: WorkspaceJarIndex) -> TweakerReport {
    let recipes = analyze_recipes(&idx);
    let tags = analyze_tags(&idx);
    let worldgen = analyze_worldgen(&idx);
    let loot_tables = analyze_loot_tables(&idx);
    let rpg = analyze_rpg_balance(workspace_dir, &idx);
    let raw_entries: Vec<RawDatapackNode> = idx
        .entries
        .iter()
        .filter(|e| !e.rel_path.starts_with("assets/"))
        .map(|e| RawDatapackNode {
            source: e.source.clone(),
            mod_id: e.mod_id.clone(),
            category: e.category.clone(),
            resource_id: e.resource_id.clone(),
            rel_path: e.rel_path.clone(),
            is_override: e.is_override,
        })
        .collect();

    TweakerReport {
        layout: idx.layout,
        scanned_jars: idx.scanned_jars,
        cache_hits: idx.cache_hits,
        override_entries: idx.override_entries,
        vanilla_indexed: idx.vanilla_indexed,
        recipes,
        tags,
        worldgen,
        loot_tables,
        rpg,
        raw_entries,
    }
}

fn analyze_recipes(idx: &WorkspaceJarIndex) -> RecipeLensData {
    let mut total_recipes = 0usize;
    let mut items = Vec::new();
    let mut by_sig: BTreeMap<String, Vec<(String, String, String)>> = BTreeMap::new();

    for e in idx.entries.iter().filter(|e| e.category == "recipe") {
        total_recipes += 1;
        let rtype = e
            .summary
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let result = e
            .summary
            .get("result")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        items.push(RecipeSummary {
            id: e.resource_id.clone(),
            recipe_type: rtype.clone(),
            result: result.clone(),
            source: e.source.clone(),
            mod_id: e.mod_id.clone(),
            rel_path: e.rel_path.clone(),
            is_override: e.is_override,
        });

        if result.is_empty() {
            continue;
        }
        let sig = if rtype.contains("crafting_shaped") {
            let pat = e
                .summary
                .get("pattern")
                .map(|v| v.to_string())
                .unwrap_or_default();
            let key = e
                .summary
                .get("key")
                .map(|v| v.to_string())
                .unwrap_or_default();
            if pat == "null" || key == "null" {
                continue;
            }
            format!("shaped|{pat}|{key}")
        } else if rtype.contains("crafting_shapeless") {
            let ing = e
                .summary
                .get("ingredients")
                .map(|v| v.to_string())
                .unwrap_or_default();
            if ing == "null" {
                continue;
            }
            format!("shapeless|{ing}")
        } else if rtype.contains("smelting") || rtype.contains("blasting") {
            let ing = e
                .summary
                .get("ingredients")
                .map(|v| v.to_string())
                .unwrap_or_default();
            if ing == "null" {
                continue;
            }
            format!("{rtype}|{ing}")
        } else {
            continue;
        };

        by_sig
            .entry(sig)
            .or_default()
            .push((e.resource_id.clone(), result, e.source.clone()));
    }

    // Sort recipes: overrides first, then modded JARs, then base Minecraft, alphabetically within each group
    items.sort_by(|a, b| {
        b.is_override
            .cmp(&a.is_override)
            .then_with(|| (a.mod_id == "minecraft").cmp(&(b.mod_id == "minecraft")))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut collisions = Vec::new();
    for (signature, entries) in by_sig {
        let unique_outputs: BTreeSet<&str> = entries.iter().map(|(_, o, _)| o.as_str()).collect();
        if unique_outputs.len() > 1 {
            collisions.push(RecipeCollision {
                signature,
                recipe_ids: entries.iter().map(|(id, _, _)| id.clone()).collect(),
                outputs: entries.iter().map(|(_, o, _)| o.clone()).collect(),
                sources: entries.iter().map(|(_, _, s)| s.clone()).collect(),
            });
        }
    }

    // Material unification scanner across `#c:` / `#forge:` ingots, ores, nuggets, plates
    let target_materials = [
        "copper", "tin", "silver", "lead", "aluminum", "aluminium", "steel", "nickel", "uranium",
        "zinc", "bronze", "electrum", "invar", "platinum", "osmium",
    ];
    let mut mat_items: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
    for e in idx.entries.iter().filter(|e| e.category == "tag_item") {
        let lower_id = e.resource_id.to_ascii_lowercase();
        let is_common = lower_id.starts_with("c:") || lower_id.starts_with("forge:");
        if !is_common {
            continue;
        }
        let path_part = lower_id.split_once(':').map(|(_, p)| p).unwrap_or("");
        for mat in target_materials {
            if path_part == format!("ingots/{mat}")
                || path_part == format!("ores/{mat}")
                || path_part == format!("nuggets/{mat}")
                || path_part == format!("plates/{mat}")
            {
                if let Some(vals) = e.summary.get("values").and_then(|v| v.as_array()) {
                    let set = mat_items
                        .entry((mat.to_string(), format!("#{}", e.resource_id)))
                        .or_default();
                    for v in vals.iter().filter_map(|x| x.as_str()) {
                        if !v.starts_with('#') {
                            set.insert(v.to_string());
                        }
                    }
                }
            }
        }
    }

    let mut unification_groups = Vec::new();
    for ((material, tag_id), items_set) in mat_items {
        let mods_set: BTreeSet<String> = items_set
            .iter()
            .filter_map(|item| item.split_once(':').map(|(ns, _)| ns.to_string()))
            .collect();
        if mods_set.len() > 1 {
            unification_groups.push(MaterialUnifyGroup {
                material,
                tag_id,
                items: items_set.into_iter().collect(),
                mods: mods_set.into_iter().collect(),
            });
        }
    }

    RecipeLensData {
        total_recipes,
        items,
        collisions,
        unification_groups,
    }
}

fn analyze_tags(idx: &WorkspaceJarIndex) -> Vec<TagSummary> {
    type MergedTag = (BTreeSet<String>, BTreeSet<String>, bool);
    let mut merged: BTreeMap<(String, String), MergedTag> = BTreeMap::new();
    for e in idx.entries.iter().filter(|e| {
        matches!(
            e.category.as_str(),
            "tag_item" | "tag_block" | "tag_damage_type" | "tag_entity_type" | "tag_biome"
        )
    }) {
        let entry = merged
            .entry((e.category.clone(), e.resource_id.clone()))
            .or_default();
        entry.1.insert(e.source.clone());
        if e.is_override {
            entry.2 = true;
        }
        if let Some(vals) = e.summary.get("values").and_then(|v| v.as_array()) {
            for v in vals.iter().filter_map(|x| x.as_str()) {
                entry.0.insert(v.to_string());
            }
        }
    }
    merged
        .into_iter()
        .map(|((category, tag_id), (vals, srcs, has_override))| TagSummary {
            category,
            tag_id,
            values: vals.into_iter().collect(),
            sources: srcs.into_iter().collect(),
            has_override,
        })
        .collect()
}

fn analyze_worldgen(idx: &WorkspaceJarIndex) -> WorldgenLensData {
    let mut salt_counts: HashMap<i64, usize> = HashMap::new();
    let mut raw_sets = Vec::new();

    for e in idx.entries.iter().filter(|e| e.category == "structure_set") {
        let salt = e.summary.get("salt").and_then(|v| v.as_i64());
        if let Some(s) = salt {
            *salt_counts.entry(s).or_insert(0) += 1;
        }
        raw_sets.push(e);
    }

    let mut structure_sets = Vec::new();
    let mut duplicate_salt_count = 0usize;
    for e in raw_sets {
        let salt = e.summary.get("salt").and_then(|v| v.as_i64());
        let spacing = e.summary.get("spacing").and_then(|v| v.as_i64());
        let separation = e.summary.get("separation").and_then(|v| v.as_i64());
        let structures = e
            .summary
            .get("structures")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let duplicate_salt = salt.is_some_and(|s| salt_counts.get(&s).copied().unwrap_or(0) > 1);
        if duplicate_salt {
            duplicate_salt_count += 1;
        }
        let crowded_warning = match (spacing, separation) {
            (Some(sp), Some(sep)) => sp <= sep || sp <= 8,
            (Some(sp), None) => sp <= 8,
            _ => false,
        };
        structure_sets.push(StructureSetInfo {
            id: e.resource_id.clone(),
            source: e.source.clone(),
            rel_path: e.rel_path.clone(),
            is_override: e.is_override,
            salt,
            spacing,
            separation,
            structures,
            duplicate_salt,
            crowded_warning,
        });
    }

    structure_sets.sort_by(|a, b| {
        b.duplicate_salt
            .cmp(&a.duplicate_salt)
            .then_with(|| b.crowded_warning.cmp(&a.crowded_warning))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut placed_features: Vec<PlacedFeatureInfo> = idx
        .entries
        .iter()
        .filter(|e| e.category == "placed_feature")
        .map(|e| {
            let feature = e
                .summary
                .get("feature")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let placement_count = e
                .summary
                .get("placement_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            let lower = e.resource_id.to_ascii_lowercase();
            let is_ore_like =
                lower.contains("ore") || feature.to_ascii_lowercase().contains("ore");
            PlacedFeatureInfo {
                id: e.resource_id.clone(),
                mod_id: e.mod_id.clone(),
                source: e.source.clone(),
                rel_path: e.rel_path.clone(),
                is_override: e.is_override,
                feature,
                placement_count,
                is_ore_like,
            }
        })
        .collect();

    placed_features.sort_by(|a, b| {
        b.is_override
            .cmp(&a.is_override)
            .then_with(|| (a.mod_id == "minecraft").cmp(&(b.mod_id == "minecraft")))
            .then_with(|| a.id.cmp(&b.id))
    });

    WorldgenLensData {
        structure_sets,
        placed_features,
        duplicate_salt_count,
    }
}

fn classify_loot_table_kind(resource_id: &str) -> &'static str {
    let path = resource_id
        .split_once(':')
        .map(|(_, p)| p)
        .unwrap_or(resource_id);
    if path.starts_with("chests/") {
        "chests"
    } else if path.starts_with("entities/") {
        "entities"
    } else if path.starts_with("blocks/") {
        "blocks"
    } else if path.starts_with("gameplay/") {
        "gameplay"
    } else if path.starts_with("archaeology/") {
        "archaeology"
    } else {
        "other"
    }
}

fn analyze_loot_tables(idx: &WorkspaceJarIndex) -> Vec<LootTableSummary> {
    let mut tables: Vec<LootTableSummary> = idx
        .entries
        .iter()
        .filter(|e| e.category == "loot_table")
        .map(|e| {
            let drops = e
                .summary
                .get("drops")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|d| {
                            Some(LootDropEntry {
                                pool: d.get("pool")?.as_u64()? as usize,
                                item: d.get("item")?.as_str()?.to_string(),
                                weight: d.get("weight").and_then(|w| w.as_i64()).unwrap_or(1),
                                rolls: d.get("rolls").cloned().unwrap_or(json!(1)),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            LootTableSummary {
                id: e.resource_id.clone(),
                mod_id: e.mod_id.clone(),
                table_kind: classify_loot_table_kind(&e.resource_id).to_string(),
                source: e.source.clone(),
                rel_path: e.rel_path.clone(),
                is_override: e.is_override,
                drops,
            }
        })
        .collect();

    // Prioritize chest/entity/gameplay/archaeology loot tables and modded overrides first
    tables.sort_by(|a, b| {
        b.is_override
            .cmp(&a.is_override)
            .then_with(|| (a.table_kind == "blocks").cmp(&(b.table_kind == "blocks")))
            .then_with(|| (a.mod_id == "minecraft").cmp(&(b.mod_id == "minecraft")))
            .then_with(|| a.id.cmp(&b.id))
    });
    tables
}

#[derive(Debug, Clone, Deserialize)]
struct DumpGearRow {
    item_id: String,
    display_name: Option<String>,
    kind: Option<String>,
    attack_damage: Option<f64>,
    attack_speed: Option<f64>,
    armor: Option<f64>,
    toughness: Option<f64>,
    durability: Option<u32>,
}

fn pretty_item_name(item_id: &str) -> String {
    let short = item_id.split_once(':').map(|(_, p)| p).unwrap_or(item_id);
    short
        .split(['_', '/'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

type VanillaGearTuple = (&'static str, Option<f64>, Option<f64>, Option<f64>, Option<f64>, u32);

fn vanilla_gear_stats(item_id: &str) -> Option<DumpGearRow> {
    let path = item_id.strip_prefix("minecraft:")?;
    // (kind, attack_damage, attack_speed, armor, toughness, durability)
    let stats: VanillaGearTuple = match path {
        // Swords (attack speed 1.6)
        "wooden_sword" => ("weapon", Some(4.0), Some(1.6), None, None, 59),
        "golden_sword" => ("weapon", Some(4.0), Some(1.6), None, None, 32),
        "stone_sword" => ("weapon", Some(5.0), Some(1.6), None, None, 131),
        "iron_sword" => ("weapon", Some(6.0), Some(1.6), None, None, 250),
        "diamond_sword" => ("weapon", Some(7.0), Some(1.6), None, None, 1561),
        "netherite_sword" => ("weapon", Some(8.0), Some(1.6), None, None, 2031),
        // Axes
        "wooden_axe" => ("weapon", Some(7.0), Some(0.8), None, None, 59),
        "golden_axe" => ("weapon", Some(7.0), Some(1.0), None, None, 32),
        "stone_axe" => ("weapon", Some(9.0), Some(0.8), None, None, 131),
        "iron_axe" => ("weapon", Some(9.0), Some(0.9), None, None, 250),
        "diamond_axe" => ("weapon", Some(9.0), Some(1.0), None, None, 1561),
        "netherite_axe" => ("weapon", Some(10.0), Some(1.0), None, None, 2031),
        // Pickaxes
        "wooden_pickaxe" => ("tool", Some(2.0), Some(1.2), None, None, 59),
        "golden_pickaxe" => ("tool", Some(2.0), Some(1.2), None, None, 32),
        "stone_pickaxe" => ("tool", Some(3.0), Some(1.2), None, None, 131),
        "iron_pickaxe" => ("tool", Some(4.0), Some(1.2), None, None, 250),
        "diamond_pickaxe" => ("tool", Some(5.0), Some(1.2), None, None, 1561),
        "netherite_pickaxe" => ("tool", Some(6.0), Some(1.2), None, None, 2031),
        // Ranged / special weapons
        "trident" => ("weapon", Some(9.0), Some(1.1), None, None, 250),
        "mace" => ("weapon", Some(6.0), Some(0.6), None, None, 500),
        "bow" => ("ranged", None, None, None, None, 384),
        "crossbow" => ("ranged", None, None, None, None, 465),
        "shield" => ("shield", None, None, None, None, 336),
        // Leather armor
        "leather_helmet" => ("armor", None, None, Some(1.0), Some(0.0), 55),
        "leather_chestplate" => ("armor", None, None, Some(3.0), Some(0.0), 80),
        "leather_leggings" => ("armor", None, None, Some(2.0), Some(0.0), 75),
        "leather_boots" => ("armor", None, None, Some(1.0), Some(0.0), 65),
        // Chainmail armor
        "chainmail_helmet" => ("armor", None, None, Some(2.0), Some(0.0), 165),
        "chainmail_chestplate" => ("armor", None, None, Some(5.0), Some(0.0), 240),
        "chainmail_leggings" => ("armor", None, None, Some(4.0), Some(0.0), 225),
        "chainmail_boots" => ("armor", None, None, Some(1.0), Some(0.0), 195),
        // Golden armor
        "golden_helmet" => ("armor", None, None, Some(2.0), Some(0.0), 77),
        "golden_chestplate" => ("armor", None, None, Some(5.0), Some(0.0), 112),
        "golden_leggings" => ("armor", None, None, Some(3.0), Some(0.0), 105),
        "golden_boots" => ("armor", None, None, Some(1.0), Some(0.0), 91),
        // Iron armor
        "iron_helmet" => ("armor", None, None, Some(2.0), Some(0.0), 165),
        "iron_chestplate" => ("armor", None, None, Some(6.0), Some(0.0), 240),
        "iron_leggings" => ("armor", None, None, Some(5.0), Some(0.0), 225),
        "iron_boots" => ("armor", None, None, Some(2.0), Some(0.0), 195),
        // Diamond armor
        "diamond_helmet" => ("armor", None, None, Some(3.0), Some(2.0), 363),
        "diamond_chestplate" => ("armor", None, None, Some(8.0), Some(2.0), 528),
        "diamond_leggings" => ("armor", None, None, Some(6.0), Some(2.0), 495),
        "diamond_boots" => ("armor", None, None, Some(3.0), Some(2.0), 429),
        // Netherite armor
        "netherite_helmet" => ("armor", None, None, Some(3.0), Some(3.0), 407),
        "netherite_chestplate" => ("armor", None, None, Some(8.0), Some(3.0), 592),
        "netherite_leggings" => ("armor", None, None, Some(6.0), Some(3.0), 555),
        "netherite_boots" => ("armor", None, None, Some(3.0), Some(3.0), 481),
        "turtle_helmet" => ("armor", None, None, Some(2.0), Some(0.0), 275),
        _ => return None,
    };

    Some(DumpGearRow {
        item_id: item_id.to_string(),
        display_name: Some(pretty_item_name(item_id)),
        kind: Some(stats.0.to_string()),
        attack_damage: stats.1,
        attack_speed: stats.2,
        armor: stats.3,
        toughness: stats.4,
        durability: Some(stats.5),
    })
}

fn infer_gear_kind_from_id(item_id: &str) -> Option<&'static str> {
    let path = item_id
        .split_once(':')
        .map(|(_, p)| p)
        .unwrap_or(item_id)
        .to_ascii_lowercase();
    if path.contains("block")
        || path.contains("ingot")
        || path.contains("nugget")
        || path.contains("template")
        || path.contains("trim")
        || path.contains("stand")
    {
        return None;
    }
    let tokens: Vec<&str> = path.split(['_', '/']).collect();
    if tokens.iter().any(|t| {
        matches!(
            *t,
            "sword"
                | "greatsword"
                | "longsword"
                | "katana"
                | "rapier"
                | "dagger"
                | "cutlass"
                | "scimitar"
                | "saber"
                | "claymore"
                | "spear"
                | "halberd"
                | "glaive"
                | "lance"
                | "scythe"
                | "mace"
                | "warhammer"
                | "battleaxe"
                | "trident"
        )
    }) {
        Some("weapon")
    } else if tokens
        .iter()
        .any(|t| matches!(*t, "bow" | "crossbow" | "longbow" | "shortbow" | "staff" | "wand"))
    {
        Some("ranged")
    } else if tokens.iter().any(|t| {
        matches!(
            *t,
            "helmet" | "chestplate" | "leggings" | "boots" | "cuirass" | "greaves" | "gauntlets"
        )
    }) {
        Some("armor")
    } else if tokens.contains(&"shield") {
        Some("shield")
    } else if tokens
        .iter()
        .any(|t| matches!(*t, "axe" | "pickaxe" | "shovel" | "hoe" | "paxel" | "hammer"))
    {
        Some("tool")
    } else {
        None
    }
}

fn discover_indexed_gear(idx: &WorkspaceJarIndex) -> BTreeMap<String, DumpGearRow> {
    let mut map: BTreeMap<String, DumpGearRow> = BTreeMap::new();

    // 1. Discover items explicitly tagged in weapon/tool/armor item tags
    for e in idx.entries.iter().filter(|e| e.category == "tag_item") {
        let tid = e.resource_id.to_ascii_lowercase();
        let tag_kind = if tid.ends_with(":swords")
            || tid.contains(":tools/melee_weapon")
            || tid.contains(":tools/swords")
            || tid.contains(":tools/spears")
            || tid.ends_with(":tridents")
            || tid.ends_with(":maces")
        {
            Some("weapon")
        } else if tid.contains("head_armor")
            || tid.contains("chest_armor")
            || tid.contains("leg_armor")
            || tid.contains("foot_armor")
            || tid.contains(":armors")
        {
            Some("armor")
        } else if tid.contains(":tools/bows")
            || tid.contains(":tools/crossbows")
            || tid.contains(":tools/ranged_weapon")
        {
            Some("ranged")
        } else if tid.contains(":tools/shields") {
            Some("shield")
        } else if tid.ends_with(":axes")
            || tid.ends_with(":pickaxes")
            || tid.ends_with(":shovels")
            || tid.ends_with(":hoes")
        {
            Some("tool")
        } else {
            None
        };

        if let Some(kind) = tag_kind {
            if let Some(vals) = e.summary.get("values").and_then(|v| v.as_array()) {
                for item_id in vals.iter().filter_map(|x| x.as_str()) {
                    if item_id.starts_with('#') {
                        continue;
                    }
                    map.entry(item_id.to_string()).or_insert_with(|| {
                        vanilla_gear_stats(item_id).unwrap_or_else(|| DumpGearRow {
                            item_id: item_id.to_string(),
                            display_name: Some(pretty_item_name(item_id)),
                            kind: Some(kind.to_string()),
                            attack_damage: None,
                            attack_speed: None,
                            armor: None,
                            toughness: None,
                            durability: None,
                        })
                    });
                }
            }
        }
    }

    // 2. Discover weapon/tool/armor items from `item_model` assets and `recipe` outputs
    for e in &idx.entries {
        let candidate_id = match e.category.as_str() {
            "item_model" => Some(e.resource_id.as_str()),
            "recipe" => e
                .summary
                .get("result")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty()),
            _ => None,
        };
        let Some(item_id) = candidate_id else {
            continue;
        };
        if map.contains_key(item_id) {
            continue;
        }
        if let Some(v_row) = vanilla_gear_stats(item_id) {
            map.insert(item_id.to_string(), v_row);
        } else if let Some(kind) = infer_gear_kind_from_id(item_id) {
            map.insert(
                item_id.to_string(),
                DumpGearRow {
                    item_id: item_id.to_string(),
                    display_name: Some(pretty_item_name(item_id)),
                    kind: Some(kind.to_string()),
                    attack_damage: None,
                    attack_speed: None,
                    armor: None,
                    toughness: None,
                    durability: None,
                },
            );
        }
    }

    map
}

fn classify_damage_family(id: &str, effects: Option<&str>) -> String {
    let l = format!("{} {}", id, effects.unwrap_or("")).to_ascii_lowercase();
    if l.contains("fire") || l.contains("burn") || l.contains("flame") || l.contains("lava") {
        "fire".to_string()
    } else if l.contains("ice") || l.contains("frost") || l.contains("freez") || l.contains("cold")
    {
        "ice".to_string()
    } else if l.contains("lightn") || l.contains("shock") || l.contains("thunder") {
        "lightning".to_string()
    } else if l.contains("magic") || l.contains("arcane") || l.contains("spell") {
        "magic".to_string()
    } else if l.contains("poison") || l.contains("venom") || l.contains("acid") {
        "poison".to_string()
    } else if l.contains("wither") || l.contains("necrot") || l.contains("dark") {
        "wither".to_string()
    } else if l.contains("bleed") || l.contains("hemorrhage") {
        "bleed".to_string()
    } else if l.contains("holy") || l.contains("radiant") || l.contains("light") {
        "holy".to_string()
    } else {
        "physical".to_string()
    }
}

fn analyze_rpg_balance(workspace_dir: &Path, idx: &WorkspaceJarIndex) -> RpgBalanceLensData {
    // 1. Seed gear from indexed JARs + base Minecraft, then overlay optional runtime gear dump
    let mut gear_map = discover_indexed_gear(idx);

    let dump_candidates = [
        workspace_dir.join("kubejs/exported/gear_stats.json"),
        workspace_dir.join(".studio/dumps/gear_stats.json"),
    ];
    let mut has_runtime_dump = false;
    for p in dump_candidates {
        if let Ok(raw) = fs::read_to_string(&p) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                let arr_val = if val.is_array() {
                    Some(val)
                } else {
                    val.get("gear").cloned()
                };
                if let Some(a) = arr_val {
                    if let Ok(rows) = serde_json::from_value::<Vec<DumpGearRow>>(a) {
                        for row in rows {
                            gear_map.insert(row.item_id.clone(), row);
                        }
                        has_runtime_dump = true;
                        break;
                    }
                }
            }
        }
    }

    let raw_gear: Vec<DumpGearRow> = gear_map.into_values().collect();

    // Compute Netherite Z-score & % vs Netherite (Weapon baseline: 12.8 DPS; Armor baseline: 11.0 per piece)
    let weapon_dps_vals: Vec<f64> = raw_gear
        .iter()
        .filter_map(|g| match (g.attack_damage, g.attack_speed) {
            (Some(d), Some(s)) if s > 0.0 => Some(d * s),
            (Some(d), None) => Some(d * 1.6),
            _ => None,
        })
        .collect();
    let (w_mean, w_std) = mean_stddev(&weapon_dps_vals);

    let mut gear = Vec::new();
    let mut outlier_count = 0usize;
    for g in raw_gear {
        let mod_id = g
            .item_id
            .split_once(':')
            .map(|(ns, _)| ns.to_string())
            .unwrap_or_else(|| "minecraft".to_string());
        let dps = match (g.attack_damage, g.attack_speed) {
            (Some(d), Some(s)) if s > 0.0 => Some((d * s * 10.0).round() / 10.0),
            (Some(d), None) => Some((d * 1.6 * 10.0).round() / 10.0),
            _ => None,
        };
        let is_armor = g.kind.as_deref() == Some("armor") || g.armor.is_some();
        let (z_score, pct_vs_netherite, outlier_level) = if let Some(d) = dps {
            let z = if w_std > 0.01 {
                Some(((d - w_mean) / w_std * 100.0).round() / 100.0)
            } else {
                None
            };
            let pct = ((d / 12.8) * 100.0).round();
            let lvl = if pct >= 180.0 || z.unwrap_or(0.0) >= 2.5 {
                outlier_count += 1;
                "extreme"
            } else if pct >= 135.0 || z.unwrap_or(0.0) >= 1.5 {
                outlier_count += 1;
                "high"
            } else {
                "normal"
            };
            (z, Some(pct), lvl.to_string())
        } else if is_armor && g.armor.is_some() {
            let score = g.armor.unwrap_or(0.0) + g.toughness.unwrap_or(0.0);
            let pct = ((score / 11.0) * 100.0).round();
            let lvl = if pct >= 180.0 {
                outlier_count += 1;
                "extreme"
            } else if pct >= 140.0 {
                outlier_count += 1;
                "high"
            } else {
                "normal"
            };
            (None, Some(pct), lvl.to_string())
        } else {
            (None, None, "normal".to_string())
        };

        gear.push(RpgGearEntry {
            display_name: g.display_name.unwrap_or_else(|| pretty_item_name(&g.item_id)),
            item_id: g.item_id,
            mod_id,
            kind: g
                .kind
                .unwrap_or_else(|| if is_armor { "armor" } else { "weapon" }.to_string()),
            attack_damage: g.attack_damage,
            attack_speed: g.attack_speed,
            dps,
            armor: g.armor,
            toughness: g.toughness,
            durability: g.durability,
            z_score,
            pct_vs_netherite,
            outlier_level,
        });
    }

    gear.sort_by(|a, b| {
        (a.outlier_level == "normal")
            .cmp(&(b.outlier_level == "normal"))
            .then_with(|| (a.mod_id == "minecraft").cmp(&(b.mod_id == "minecraft")))
            .then_with(|| {
                b.pct_vs_netherite
                    .unwrap_or(0.0)
                    .partial_cmp(&a.pct_vs_netherite.unwrap_or(0.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.item_id.cmp(&b.item_id))
    });

    // 2. All individual DamageType entries + Elemental DamageType overlaps
    let mut damage_types = Vec::new();
    let mut by_family: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)> = BTreeMap::new();
    for e in idx.entries.iter().filter(|e| e.category == "damage_type") {
        let effects = e
            .summary
            .get("effects")
            .and_then(|v| v.as_str())
            .map(ToString::to_string);
        let scaling = e
            .summary
            .get("scaling")
            .and_then(|v| v.as_str())
            .unwrap_or("when_caused_by_living_non_player")
            .to_string();
        let exhaustion = e
            .summary
            .get("exhaustion")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let fam = classify_damage_family(&e.resource_id, effects.as_deref());

        damage_types.push(DamageTypeSummary {
            id: e.resource_id.clone(),
            mod_id: e.mod_id.clone(),
            source: e.source.clone(),
            family: fam.clone(),
            scaling,
            exhaustion,
            effects,
            rel_path: e.rel_path.clone(),
            is_override: e.is_override,
        });

        if fam == "physical" {
            continue;
        }
        let slot = by_family.entry(fam).or_default();
        slot.0.insert(e.resource_id.clone());
        let ns = e
            .resource_id
            .split_once(':')
            .map(|(n, _)| n.to_string())
            .unwrap_or_else(|| e.mod_id.clone());
        slot.1.insert(ns);
    }

    damage_types.sort_by(|a, b| {
        b.is_override
            .cmp(&a.is_override)
            .then_with(|| (a.mod_id == "minecraft").cmp(&(b.mod_id == "minecraft")))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut damage_families = Vec::new();
    let mut overlapping_families = 0usize;
    for (family, (ids, mods)) in by_family {
        let overlap_warning = mods.len() > 1;
        if overlap_warning {
            overlapping_families += 1;
        }
        damage_families.push(DamageFamilyOverlap {
            family,
            damage_type_ids: ids.into_iter().collect(),
            mod_count: mods.len(),
            overlap_warning,
        });
    }

    RpgBalanceLensData {
        gear,
        damage_types,
        damage_families,
        outlier_count,
        overlapping_families,
        has_runtime_dump,
    }
}

fn mean_stddev(vals: &[f64]) -> (f64, f64) {
    if vals.is_empty() {
        return (0.0, 0.0);
    }
    let n = vals.len() as f64;
    let mean = vals.iter().sum::<f64>() / n;
    let var = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n;
    (mean, var.sqrt())
}

// ============================================================================
// Patch Generators (All Non-Destructive via `patch_writer.rs`)
// ============================================================================

fn workspace_layout(workspace_dir: &Path) -> McDataLayout {
    let manifest = PackManifest::load(workspace_dir).ok();
    let mc = manifest
        .as_ref()
        .map(|m| m.mc_version.as_str())
        .unwrap_or("1.21.1");
    let loader = manifest
        .as_ref()
        .map(|m| m.loader)
        .unwrap_or(ModLoader::Fabric);
    McDataLayout::for_version(mc, loader)
}

/// Lens 1a: Remove a colliding recipe ID via managed KubeJS script.
pub fn tweak_remove_recipe(
    workspace_dir: &Path,
    recipe_id: &str,
    dry_run: bool,
    skip_snapshot: bool,
) -> Result<PatchPreview> {
    let code = format!(
        "ServerEvents.recipes(event => {{\n  event.remove({{ id: '{}' }})\n}})",
        recipe_id.replace('\'', "\\'")
    );
    append_managed_kubejs_block(
        workspace_dir,
        "recipes",
        &format!("Remove recipe {recipe_id}"),
        &code,
        dry_run,
        skip_snapshot,
    )
}

/// Lens 1b: Replace a recipe input globally via managed KubeJS script.
pub fn tweak_replace_recipe_input(
    workspace_dir: &Path,
    from_item: &str,
    to_item: &str,
    dry_run: bool,
    skip_snapshot: bool,
) -> Result<PatchPreview> {
    let code = format!(
        "ServerEvents.recipes(event => {{\n  event.replaceInput({{ input: '{f}' }}, '{f}', '{t}')\n}})",
        f = from_item.replace('\'', "\\'"),
        t = to_item.replace('\'', "\\'")
    );
    append_managed_kubejs_block(
        workspace_dir,
        "recipes",
        &format!("Replace input {from_item} -> {to_item}"),
        &code,
        dry_run,
        skip_snapshot,
    )
}

/// Lens 1c: Material unification (`kubejs` script or `almost_unified` config).
pub fn tweak_unify_material(
    workspace_dir: &Path,
    material: &str,
    canonical_mod: &str,
    target_mode: &str,
    dry_run: bool,
    skip_snapshot: bool,
) -> Result<PatchPreview> {
    let layout = workspace_layout(workspace_dir);
    let ns = &layout.common_tag_ns;
    if target_mode.eq_ignore_ascii_case("almost_unified") {
        let rel = "config/almostunified/unify.json";
        let mut cfg: Value = fs::read_to_string(workspace_dir.join(rel))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| {
                json!({
                    "modPriorities": [],
                    "stoneStrata": ["stone", "deepslate", "netherrack", "end_stone"],
                    "tags": [],
                    "materials": []
                })
            });
        if let Some(arr) = cfg.get_mut("modPriorities").and_then(|v| v.as_array_mut()) {
            if !arr.iter().any(|x| x.as_str() == Some(canonical_mod)) {
                arr.insert(0, Value::String(canonical_mod.to_string()));
            }
        }
        if let Some(arr) = cfg.get_mut("tags").and_then(|v| v.as_array_mut()) {
            let tag = format!("{ns}:ingots/{material}");
            if !arr.iter().any(|x| x.as_str() == Some(tag.as_str())) {
                arr.push(Value::String(tag));
            }
        }
        return apply_managed_patch(
            workspace_dir,
            rel,
            &serde_json::to_string_pretty(&cfg)?,
            &format!("pre_unify_{material}"),
            dry_run,
            skip_snapshot,
        );
    }

    let code = format!(
        "ServerEvents.recipes(event => {{\n  const tag = '#{ns}:ingots/{material}';\n  const preferred = '{canonical_mod}:{material}_ingot';\n  event.replaceInput({{ input: tag }}, tag, tag);\n  event.replaceOutput({{ output: tag }}, tag, preferred);\n}})"
    );
    append_managed_kubejs_block(
        workspace_dir,
        "unify",
        &format!("Unify {material} -> {canonical_mod}"),
        &code,
        dry_run,
        skip_snapshot,
    )
}

/// Lens 1d: Ban Item (removes recipes, strips tags, and writes JEI/EMI client hide script).
pub fn tweak_ban_item(
    workspace_dir: &Path,
    item_id: &str,
    dry_run: bool,
    skip_snapshot: bool,
) -> Result<Vec<PatchPreview>> {
    let escaped = item_id.replace('\'', "\\'");
    let server_code = format!(
        "ServerEvents.recipes(event => {{\n  event.remove({{ output: '{escaped}' }});\n  event.remove({{ input: '{escaped}' }});\n}});\nServerEvents.tags('item', event => {{\n  event.removeAllTagsFrom('{escaped}');\n}});"
    );
    let p1 = append_managed_kubejs_block(
        workspace_dir,
        "banned_items",
        &format!("Ban item {item_id} (recipes + tags)"),
        &server_code,
        dry_run,
        skip_snapshot,
    )?;

    let client_rel = "kubejs/client_scripts/studio_banned_hide.js";
    let existing = fs::read_to_string(workspace_dir.join(client_rel)).unwrap_or_else(|_| {
        "// Managed by Modpack Studio — hides banned items in JEI/EMI.\n".to_string()
    });
    let next_client = format!(
        "{}\nJEIEvents.hideItems(event => {{ event.hide('{escaped}'); }});\n",
        existing.trim_end()
    );
    let p2 = apply_managed_patch(
        workspace_dir,
        client_rel,
        &next_client,
        &format!("pre_ban_hide_{item_id}"),
        dry_run,
        true, // snapshot already taken by p1
    )?;
    Ok(vec![p1, p2])
}

/// Lens 2: Write a managed datapack tag override (`replace: false` by default) using `McDataLayout`.
pub fn tweak_override_tag(
    workspace_dir: &Path,
    category: &str,
    tag_id: &str,
    values: &[String],
    replace: bool,
    dry_run: bool,
    skip_snapshot: bool,
) -> Result<PatchPreview> {
    let layout = workspace_layout(workspace_dir);
    let (ns, name) = tag_id
        .trim_start_matches('#')
        .split_once(':')
        .ok_or_else(|| CoreError::Other(format!("Invalid tag ID `{tag_id}` (expected ns:path)")))?;
    let folder = match category {
        "tag_block" => layout.block_tags_dir.as_str(),
        "tag_damage_type" => layout.damage_type_tags_dir.as_str(),
        "tag_entity_type" => "tags/entity_type",
        "tag_biome" => "tags/worldgen/biome",
        _ => layout.item_tags_dir.as_str(),
    };
    let rel = managed_datapack_rel_path(workspace_dir, &format!("{ns}/{folder}/{name}.json"));
    let body = json!({
        "replace": replace,
        "values": values
    });
    apply_managed_patch(
        workspace_dir,
        &rel,
        &serde_json::to_string_pretty(&body)?,
        &format!("pre_tag_override_{name}"),
        dry_run,
        skip_snapshot,
    )
}

#[derive(Debug, Clone, Deserialize)]
pub struct StructureSetOverrideOpts {
    pub source: String,
    pub rel_path: String,
    pub is_override: bool,
    pub new_salt: Option<i64>,
    pub new_spacing: Option<i64>,
    pub new_separation: Option<i64>,
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default)]
    pub skip_snapshot: bool,
}

/// Lens 3a: Override a `structure_set` with a unique salt and/or updated spacing/separation.
pub fn tweak_override_structure_set(
    workspace_dir: &Path,
    opts: &StructureSetOverrideOpts,
) -> Result<PatchPreview> {
    let raw = read_indexed_entry_raw(
        workspace_dir,
        &opts.source,
        &opts.rel_path,
        opts.is_override,
    )?;
    let mut val: Value = serde_json::from_str(&raw)?;
    if let Some(placement) = val.get_mut("placement").and_then(|v| v.as_object_mut()) {
        if let Some(s) = opts.new_salt {
            placement.insert("salt".to_string(), json!(s));
        }
        if let Some(sp) = opts.new_spacing {
            placement.insert("spacing".to_string(), json!(sp));
        }
        if let Some(sep) = opts.new_separation {
            placement.insert("separation".to_string(), json!(sep));
        }
    }
    let target_rel = managed_datapack_rel_path(workspace_dir, &opts.rel_path);
    apply_managed_patch(
        workspace_dir,
        &target_rel,
        &serde_json::to_string_pretty(&val)?,
        "pre_structure_set_override",
        opts.dry_run,
        opts.skip_snapshot,
    )
}

/// Lens 3b: Disable a `placed_feature` by writing an empty placement override.
pub fn tweak_disable_placed_feature(
    workspace_dir: &Path,
    feature_id: &str,
    dry_run: bool,
    skip_snapshot: bool,
) -> Result<PatchPreview> {
    let (ns, name) = feature_id
        .split_once(':')
        .ok_or_else(|| CoreError::Other(format!("Invalid feature ID: {feature_id}")))?;
    let rel = managed_datapack_rel_path(
        workspace_dir,
        &format!("{ns}/worldgen/placed_feature/{name}.json"),
    );
    let body = json!({
        "feature": feature_id,
        "placement": []
    });
    apply_managed_patch(
        workspace_dir,
        &rel,
        &serde_json::to_string_pretty(&body)?,
        &format!("pre_disable_feature_{name}"),
        dry_run,
        skip_snapshot,
    )
}

/// Lens 4: Remove an item from a loot table or scale its drop weight via KubeJS override.
pub fn tweak_modify_loot_table(
    workspace_dir: &Path,
    table_id: &str,
    item_id: &str,
    action: &str, // "remove" | "scale"
    weight_multiplier: Option<f64>,
    dry_run: bool,
    skip_snapshot: bool,
) -> Result<PatchPreview> {
    let t = table_id.replace('\'', "\\'");
    let it = item_id.replace('\'', "\\'");
    let code = if action.eq_ignore_ascii_case("scale") {
        let mult = weight_multiplier.unwrap_or(0.5);
        format!(
            "LootJS.modifiers(event => {{\n  event.addLootTableModifier('{t}').modifyLoot('{it}', item => item.withCount(Math.max(1, Math.round(item.count * {mult}))));\n}});"
        )
    } else {
        format!(
            "LootJS.modifiers(event => {{\n  event.addLootTableModifier('{t}').removeLoot('{it}');\n}});"
        )
    };
    append_managed_kubejs_block(
        workspace_dir,
        "loot",
        &format!("Loot tweak ({action}) {item_id} in {table_id}"),
        &code,
        dry_run,
        skip_snapshot,
    )
}

#[derive(Debug, Clone, Deserialize)]
pub struct RpgGearPatchOpts {
    pub item_id: String,
    pub attack_damage: Option<f64>,
    pub attack_speed: Option<f64>,
    pub armor: Option<f64>,
    pub toughness: Option<f64>,
    pub durability: Option<u32>,
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default)]
    pub skip_snapshot: bool,
}

/// Lens 5a: Patch RPG weapon/armor stats via KubeJS `ItemEvents.modification`.
pub fn tweak_patch_rpg_gear(
    workspace_dir: &Path,
    opts: &RpgGearPatchOpts,
) -> Result<PatchPreview> {
    let mut lines = Vec::new();
    if let Some(d) = opts.attack_damage {
        lines.push(format!("    item.attackDamage = {d};"));
    }
    if let Some(s) = opts.attack_speed {
        lines.push(format!("    item.attackSpeed = {s};"));
    }
    if let Some(a) = opts.armor {
        lines.push(format!("    item.armorProtection = {a};"));
    }
    if let Some(t) = opts.toughness {
        lines.push(format!("    item.armorToughness = {t};"));
    }
    if let Some(m) = opts.durability {
        lines.push(format!("    item.maxDamage = {m};"));
    }
    let code = format!(
        "ItemEvents.modification(event => {{\n  event.modify('{}', item => {{\n{}\n  }});\n}});",
        opts.item_id.replace('\'', "\\'"),
        lines.join("\n")
    );
    append_managed_kubejs_block(
        workspace_dir,
        "rpg_balance",
        &format!("Balance patch for {}", opts.item_id),
        &code,
        opts.dry_run,
        opts.skip_snapshot,
    )
}

/// Lens 5b: Unify elemental `DamageType` family into a version-aware `minecraft:tags/damage_type/is_<family>.json`.
pub fn tweak_unify_damage_types(
    workspace_dir: &Path,
    family: &str,
    damage_type_ids: &[String],
    include_kubejs_hook: bool,
    dry_run: bool,
    skip_snapshot: bool,
) -> Result<Vec<PatchPreview>> {
    let layout = workspace_layout(workspace_dir);
    let safe_fam = family.trim().to_ascii_lowercase();
    let tag_rel = managed_datapack_rel_path(
        workspace_dir,
        &format!("minecraft/{}/is_{safe_fam}.json", layout.damage_type_tags_dir),
    );
    let body = json!({
        "replace": false,
        "values": damage_type_ids
    });
    let mut previews = vec![apply_managed_patch(
        workspace_dir,
        &tag_rel,
        &serde_json::to_string_pretty(&body)?,
        &format!("pre_unify_damage_{safe_fam}"),
        dry_run,
        skip_snapshot,
    )?];

    if include_kubejs_hook {
        let code = format!(
            "// Normalized damage family `#{safe_fam}` tag hook\nEntityEvents.hurt(event => {{\n  if (event.source.type().is('#minecraft:is_{safe_fam}')) {{\n    // Shared elemental resistance/weakness hook\n  }}\n}});"
        );
        previews.push(append_managed_kubejs_block(
            workspace_dir,
            "damage_unify",
            &format!("Unified {safe_fam} damage hook"),
            &code,
            dry_run,
            true,
        )?);
    }
    Ok(previews)
}

/// Lens 6: Copy a JAR's raw `data/` JSON entry into the pack's managed datapack override folder.
pub fn tweak_copy_raw_as_override(
    workspace_dir: &Path,
    source: &str,
    rel_path: &str,
    is_override: bool,
    dry_run: bool,
    skip_snapshot: bool,
) -> Result<PatchPreview> {
    let raw = read_indexed_entry_raw(workspace_dir, source, rel_path, is_override)?;
    let target_rel = managed_datapack_rel_path(workspace_dir, rel_path);
    apply_managed_patch(
        workspace_dir,
        &target_rel,
        &raw,
        "pre_copy_raw_override",
        dry_run,
        skip_snapshot,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::init_pack;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;

    #[test]
    fn six_lens_tweaker_scans_collisions_salts_loot_rpg_and_writes_overrides() {
        let dir = tempdir().unwrap();
        init_pack(dir.path(), "TweakPack", "1.21.1", ModLoader::NeoForge).unwrap();
        let mods = dir.path().join("mods");
        fs::create_dir_all(&mods).unwrap();

        // Mod A + Mod B with duplicate crafting recipe, duplicate tin ingot, duplicate structure salt, loot drop, sword, and fire damage types
        for (jar_name, mod_id, output) in [
            ("mod_a.jar", "mod_a", "mod_a:flame_sword"),
            ("mod_b.jar", "mod_b", "mod_b:ruby_chestplate"),
        ] {
            let f = fs::File::create(mods.join(jar_name)).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            z.start_file("fabric.mod.json", opts).unwrap();
            z.write_all(format!(r#"{{"id":"{mod_id}"}}"#).as_bytes())
                .unwrap();
            z.start_file(format!("data/{mod_id}/recipe/gear.json"), opts)
                .unwrap();
            z.write_all(
                format!(
                    r#"{{"type":"minecraft:crafting_shaped","pattern":["A"],"key":{{"A":{{"item":"minecraft:iron_ingot"}}}},"result":{{"id":"{output}"}}}}"#
                )
                .as_bytes(),
            )
            .unwrap();
            z.start_file("data/c/tags/item/ingots/tin.json", opts)
                .unwrap();
            z.write_all(format!(r#"{{"values":["{mod_id}:tin_ingot"]}}"#).as_bytes())
                .unwrap();
            z.start_file(
                format!("data/{mod_id}/worldgen/structure_set/tower.json"),
                opts,
            )
            .unwrap();
            z.write_all(
                br#"{"structures":[{"structure":"mod:tower","weight":1}],"placement":{"type":"minecraft:random_spread","salt":77777,"spacing":16,"separation":6}}"#,
            )
            .unwrap();
            z.start_file(format!("data/{mod_id}/loot_table/chests/tower.json"), opts)
                .unwrap();
            z.write_all(
                br#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:diamond","weight":10}]}]}"#,
            )
            .unwrap();
            z.start_file(format!("data/{mod_id}/damage_type/hellfire.json"), opts)
                .unwrap();
            z.write_all(br#"{"message_id":"hellfire","scaling":"always","exhaustion":0.1}"#)
                .unwrap();
            z.finish().unwrap();
        }

        let report = scan_tweaker_workbench(dir.path()).unwrap();
        assert_eq!(report.recipes.items.len(), 2);
        assert_eq!(report.recipes.collisions.len(), 1);
        assert_eq!(report.recipes.unification_groups.len(), 1);
        assert_eq!(report.worldgen.duplicate_salt_count, 2);
        assert_eq!(report.loot_tables.len(), 2);
        assert_eq!(report.rpg.gear.len(), 2);
        assert_eq!(report.rpg.damage_types.len(), 2);
        assert_eq!(report.rpg.overlapping_families, 1);

        // Apply structure salt override & verify managed datapack written
        let preview = tweak_override_structure_set(
            dir.path(),
            &StructureSetOverrideOpts {
                source: "mod_a.jar".to_string(),
                rel_path: "data/mod_a/worldgen/structure_set/tower.json".to_string(),
                is_override: false,
                new_salt: Some(987654321),
                new_spacing: Some(28),
                new_separation: Some(10),
                dry_run: false,
                skip_snapshot: false,
            },
        )
        .unwrap();
        assert!(preview.applied);
        assert!(preview.after.contains("987654321"));

        // Ban item generates both server + client hide scripts
        let ban_previews = tweak_ban_item(dir.path(), "mod_b:ruby_chestplate", false, false).unwrap();
        assert_eq!(ban_previews.len(), 2);
        assert!(dir
            .path()
            .join("kubejs/client_scripts/studio_banned_hide.js")
            .is_file());
    }
}
