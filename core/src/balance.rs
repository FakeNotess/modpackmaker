use crate::error::{CoreError, Result};
use crate::java::detect_java_installations;
use crate::manifest::PackManifest;
use crate::server_runner::{
    cleanup_runner_temp_files, ensure_java_for_mc, ensure_kubejs_in_runner_mods,
    ensure_managed_server,
};
use crate::snapshot::create_snapshot;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeadlessDumpResult {
    pub success: bool,
    pub duration_secs: u64,
    pub dumped_gear_count: usize,
    pub dumped_damage_types: usize,
    pub reason: String,
    pub report: BalanceAuditReport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GearEntry {
    pub item_id: String,
    pub display_name: String,
    pub mod_id: String,
    pub source_jar: String,
    pub kind: String, // "weapon" | "armor"
    pub slot: String, // "sword" | "axe" | "heavy" | "ranged" | "magic" | "helmet" | "chestplate" | "leggings" | "boots"
    pub attack_damage: Option<f64>,
    pub attack_speed: Option<f64>,
    pub dps: Option<f64>,
    pub armor: Option<f64>,
    pub toughness: Option<f64>,
    #[serde(default)]
    pub knockback_resistance: Option<f64>,
    pub durability: Option<u32>,
    pub stat_source: String,
    pub outlier_level: String, // "normal" | "high" | "extreme" | "unknown"
    pub outlier_reason: Option<String>,
    #[serde(default)]
    pub z_score: Option<f64>,
    #[serde(default)]
    pub pct_vs_netherite: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamageTypeEntry {
    pub id: String,
    pub mod_id: String,
    pub source: String,
    pub message_id: String,
    pub scaling: String,
    pub effects: Option<String>,
    pub exhaustion: f64,
    pub tags: Vec<String>,
    pub family: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamageFamilySummary {
    pub family: String,
    pub count: usize,
    pub mod_count: usize,
    pub damage_type_ids: Vec<String>,
    pub overlap_warning: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BalanceAuditReport {
    pub gear: Vec<GearEntry>,
    pub damage_types: Vec<DamageTypeEntry>,
    pub damage_families: Vec<DamageFamilySummary>,
    pub scanned_jars: usize,
    pub scanned_datapacks: usize,
    pub stats_with_numbers: usize,
    pub outlier_count: usize,
    pub overlapping_families: usize,
    pub has_runtime_dump: bool,
}

#[derive(Debug, Deserialize)]
struct DumpGearItem {
    item_id: String,
    display_name: Option<String>,
    kind: Option<String>,
    slot: Option<String>,
    attack_damage: Option<f64>,
    attack_speed: Option<f64>,
    armor: Option<f64>,
    toughness: Option<f64>,
    knockback_resistance: Option<f64>,
    durability: Option<u32>,
}

/// Scans mods/*.jar, datapacks/, kubejs/data/, config/, and optional exported runtime dumps
/// to list weapons & armor with OP outlier detection and identify overlapping damage types.
pub fn scan_balance_audit(workspace_dir: &Path) -> BalanceAuditReport {
    let mut gear_map: BTreeMap<String, GearEntry> = BTreeMap::new();
    let mut damage_map: BTreeMap<String, DamageTypeEntry> = BTreeMap::new();
    let mut damage_tags: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut lang_names: HashMap<String, String> = HashMap::new();

    let mut scanned_jars = 0usize;
    let mut scanned_datapacks = 0usize;

    // Seed vanilla Netherite/Diamond/Iron baselines for clear comparison.
    seed_vanilla_baselines(&mut gear_map);

    // 1. Scan mods/*.jar
    let mods_dir = workspace_dir.join("mods");
    if let Ok(entries) = fs::read_dir(&mods_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_jar = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("jar"))
                .unwrap_or(false);
            if !is_jar {
                continue;
            }
            let source_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown.jar")
                .to_string();
            if scan_zip_archive(
                &path,
                &source_name,
                &mut gear_map,
                &mut damage_map,
                &mut damage_tags,
                &mut lang_names,
            ) {
                scanned_jars += 1;
            }
        }
    }

    // 2. Scan datapacks/*.zip and extracted datapacks/*
    let datapacks_dir = workspace_dir.join("datapacks");
    if let Ok(entries) = fs::read_dir(&datapacks_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("datapack")
                .to_string();
            if path.is_file()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("zip"))
                    .unwrap_or(false)
            {
                if scan_zip_archive(
                    &path,
                    &format!("datapacks/{name}"),
                    &mut gear_map,
                    &mut damage_map,
                    &mut damage_tags,
                    &mut lang_names,
                ) {
                    scanned_datapacks += 1;
                }
            } else if path.is_dir() {
                scan_data_dir(
                    &path.join("data"),
                    &format!("datapacks/{name}"),
                    &mut gear_map,
                    &mut damage_map,
                    &mut damage_tags,
                );
                scanned_datapacks += 1;
            }
        }
    }

    // 3. Scan kubejs/data/ for custom damage types & tags
    let kubejs_data = workspace_dir.join("kubejs").join("data");
    if kubejs_data.is_dir() {
        scan_data_dir(
            &kubejs_data,
            "kubejs/data",
            &mut gear_map,
            &mut damage_map,
            &mut damage_tags,
        );
    }

    // 4. Scan runtime stat dump from `.studio/dumps/gear_stats.json` (preferred) or legacy `kubejs/exported/modpack_studio_gear.json`
    let studio_dump_path = workspace_dir
        .join(".studio")
        .join("dumps")
        .join("gear_stats.json");
    let legacy_dump_path = workspace_dir
        .join("kubejs")
        .join("exported")
        .join("modpack_studio_gear.json");
    let dump_path = if studio_dump_path.is_file() {
        studio_dump_path
    } else {
        legacy_dump_path
    };
    let has_runtime_dump = dump_path.is_file();
    if has_runtime_dump {
        if let Ok(raw) = fs::read_to_string(&dump_path) {
            if let Ok(items) = serde_json::from_str::<Vec<DumpGearItem>>(&raw) {
                for d in items {
                    let (mod_id, item_path) = split_id(&d.item_id);
                    let (inferred_kind, inferred_slot) =
                        classify_gear_name(item_path).unwrap_or(("weapon", "sword"));
                    let kind = d.kind.unwrap_or_else(|| inferred_kind.to_string());
                    let slot = d.slot.unwrap_or_else(|| inferred_slot.to_string());
                    let display = d
                        .display_name
                        .or_else(|| lang_names.get(&d.item_id).cloned())
                        .unwrap_or_else(|| humanize_id(item_path));
                    let entry = gear_map.entry(d.item_id.clone()).or_insert(GearEntry {
                        item_id: d.item_id.clone(),
                        display_name: display,
                        mod_id: mod_id.to_string(),
                        source_jar: "kubejs/exported".to_string(),
                        kind,
                        slot,
                        attack_damage: None,
                        attack_speed: None,
                        dps: None,
                        armor: None,
                        toughness: None,
                        knockback_resistance: None,
                        durability: None,
                        stat_source: "kubejs_dump".to_string(),
                        outlier_level: "unknown".to_string(),
                        outlier_reason: None,
                        z_score: None,
                        pct_vs_netherite: None,
                    });
                    if d.attack_damage.is_some() {
                        entry.attack_damage = d.attack_damage;
                    }
                    if d.attack_speed.is_some() {
                        entry.attack_speed = d.attack_speed;
                    }
                    if d.armor.is_some() {
                        entry.armor = d.armor;
                    }
                    if d.toughness.is_some() {
                        entry.toughness = d.toughness;
                    }
                    if d.knockback_resistance.is_some() {
                        entry.knockback_resistance = d.knockback_resistance;
                    }
                    if d.durability.is_some() {
                        entry.durability = d.durability;
                    }
                    entry.stat_source = "kubejs_dump".to_string();
                }
            }
        }
    }

    // 4b. Scan runtime damage type dump from `.studio/dumps/damage_types.json` (preferred) or legacy path
    let studio_dt_path = workspace_dir
        .join(".studio")
        .join("dumps")
        .join("damage_types.json");
    let legacy_dt_path = workspace_dir
        .join("kubejs")
        .join("exported")
        .join("modpack_studio_damage_types.json");
    let dt_dump_path = if studio_dt_path.is_file() {
        studio_dt_path
    } else {
        legacy_dt_path
    };
    if dt_dump_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&dt_dump_path) {
            if let Ok(ids) = serde_json::from_str::<Vec<String>>(&raw) {
                for id in ids {
                    let (mod_id, id_path) = split_id(&id);
                    damage_map.entry(id.clone()).or_insert_with(|| DamageTypeEntry {
                        id: id.clone(),
                        mod_id: mod_id.to_string(),
                        source: "kubejs/exported".to_string(),
                        message_id: id_path.to_string(),
                        scaling: "runtime".to_string(),
                        effects: None,
                        exhaustion: 0.0,
                        tags: Vec::new(),
                        family: "other".to_string(),
                    });
                }
            }
        }
    }

    // Apply localized names from en_us.json where available
    for (id, entry) in gear_map.iter_mut() {
        if let Some(loc) = lang_names.get(id) {
            entry.display_name = loc.clone();
        }
        if let (Some(dmg), Some(spd)) = (entry.attack_damage, entry.attack_speed) {
            if spd > 0.0 {
                entry.dps = Some((dmg * spd * 10.0).round() / 10.0);
            }
        }
    }

    // Compute population stats for Z-score calculation (weapon DPS/damage & armor)
    let weapon_vals: Vec<f64> = gear_map
        .values()
        .filter(|e| e.kind == "weapon")
        .filter_map(|e| e.dps.or(e.attack_damage))
        .collect();
    let armor_vals: Vec<f64> = gear_map
        .values()
        .filter(|e| e.kind == "armor")
        .filter_map(|e| e.armor)
        .collect();
    let (w_mean, w_std) = mean_and_std(&weapon_vals);
    let (a_mean, a_std) = mean_and_std(&armor_vals);

    // Flag OP outliers against Netherite baseline + attach Z-score and % delta
    let mut stats_with_numbers = 0usize;
    let mut outlier_count = 0usize;
    for entry in gear_map.values_mut() {
        let has_num = entry.attack_damage.is_some()
            || entry.armor.is_some()
            || entry.toughness.is_some();
        if has_num {
            stats_with_numbers += 1;
        }
        if entry.kind == "weapon" {
            if let Some(val) = entry.dps.or(entry.attack_damage) {
                if w_std > 0.001 {
                    entry.z_score = Some(((val - w_mean) / w_std * 100.0).round() / 100.0);
                }
                let baseline = if entry.dps.is_some() { 12.8 } else { 8.0 };
                entry.pct_vs_netherite =
                    Some((((val - baseline) / baseline) * 1000.0).round() / 10.0);
            }
        } else if let Some(arm) = entry.armor {
            if a_std > 0.001 {
                entry.z_score = Some(((arm - a_mean) / a_std * 100.0).round() / 100.0);
            }
            let baseline = match entry.slot.as_str() {
                "chestplate" => 8.0,
                "leggings" => 6.0,
                "helmet" | "boots" => 3.0,
                _ => 5.0,
            };
            entry.pct_vs_netherite =
                Some((((arm - baseline) / baseline) * 1000.0).round() / 10.0);
        }
        if entry.stat_source == "vanilla_baseline" {
            entry.outlier_level = "normal".to_string();
            continue;
        }
        let (level, reason) = evaluate_outlier(entry);
        if level == "high" || level == "extreme" {
            outlier_count += 1;
        }
        entry.outlier_level = level.to_string();
        entry.outlier_reason = reason;
    }

    // Attach tags & classify elemental families for damage types
    for (id, dt) in damage_map.iter_mut() {
        if let Some(tags) = damage_tags.get(id) {
            dt.tags = tags.iter().cloned().collect();
        }
        dt.family = classify_damage_family(&dt.id, &dt.message_id, &dt.tags).to_string();
    }

    // Build family overlap summaries
    let mut family_buckets: BTreeMap<String, (BTreeSet<String>, Vec<String>)> = BTreeMap::new();
    for dt in damage_map.values() {
        let bucket = family_buckets
            .entry(dt.family.clone())
            .or_insert_with(|| (BTreeSet::new(), Vec::new()));
        bucket.0.insert(dt.mod_id.clone());
        bucket.1.push(dt.id.clone());
    }

    let mut damage_families: Vec<DamageFamilySummary> = family_buckets
        .into_iter()
        .map(|(family, (mods, ids))| {
            let count = ids.len();
            let mod_count = mods.len();
            let overlap_warning = family != "other" && count >= 2 && mod_count >= 2;
            DamageFamilySummary {
                family,
                count,
                mod_count,
                damage_type_ids: ids,
                overlap_warning,
            }
        })
        .collect();

    damage_families.sort_by(|a, b| {
        b.overlap_warning
            .cmp(&a.overlap_warning)
            .then_with(|| b.count.cmp(&a.count))
            .then_with(|| a.family.cmp(&b.family))
    });

    let overlapping_families = damage_families.iter().filter(|f| f.overlap_warning).count();

    let mut gear: Vec<GearEntry> = gear_map.into_values().collect();
    gear.sort_by(|a, b| {
        outlier_rank(&b.outlier_level)
            .cmp(&outlier_rank(&a.outlier_level))
            .then_with(|| {
                b.attack_damage
                    .unwrap_or(-1.0)
                    .partial_cmp(&a.attack_damage.unwrap_or(-1.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| {
                b.armor
                    .unwrap_or(-1.0)
                    .partial_cmp(&a.armor.unwrap_or(-1.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.item_id.cmp(&b.item_id))
    });

    let damage_types: Vec<DamageTypeEntry> = damage_map.into_values().collect();

    BalanceAuditReport {
        gear,
        damage_types,
        damage_families,
        scanned_jars,
        scanned_datapacks,
        stats_with_numbers,
        outlier_count,
        overlapping_families,
        has_runtime_dump,
    }
}

/// Writes a KubeJS server script (`kubejs/server_scripts/__studio_audit_dump.js`) that adds
/// `/modpackstudio_dump_gear` in-game AND supports one-shot automatic headless dumping
/// into `.studio/dumps/gear_stats.json` and `.studio/dumps/damage_types.json`, stopping the server cleanly.
pub fn write_kubejs_gear_dumper(workspace_dir: &Path) -> Result<String> {
    let rel = "kubejs/server_scripts/__studio_audit_dump.js";
    let target = workspace_dir.join(rel);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let script = r#"// Generated by Modpack Studio — Balance Workbench
// Supports both `/modpackstudio_dump_gear` in-game and automatic headless dumps from Modpack Studio.

function modpackStudioCollectAndWrite(server) {
  const out = [];
  Ingredient.all.itemIds.forEach(id => {
    try {
      const stack = Item.of(id);
      const item = stack.item;
      if (!item) return;
      const maxDamage = item.maxDamage || 0;
      const attackDamage = typeof item.attackDamage === 'number' ? item.attackDamage : null;
      const defense = typeof item.defense === 'number' ? item.defense : null;
      const toughness = typeof item.toughness === 'number' ? item.toughness : null;
      const knockbackResistance = typeof item.knockbackResistance === 'number' ? item.knockbackResistance : null;
      if (attackDamage !== null && attackDamage > 0) {
        out.push({
          item_id: String(id),
          display_name: stack.hoverName ? String(stack.hoverName.string) : String(id),
          kind: 'weapon',
          attack_damage: attackDamage + 1,
          attack_speed: 1.6,
          durability: maxDamage > 0 ? maxDamage : null
        });
      } else if (defense !== null && defense > 0) {
        out.push({
          item_id: String(id),
          display_name: stack.hoverName ? String(stack.hoverName.string) : String(id),
          kind: 'armor',
          armor: defense,
          toughness: toughness || 0,
          knockback_resistance: knockbackResistance || 0,
          durability: maxDamage > 0 ? maxDamage : null
        });
      }
    } catch (e) {}
  });
  JsonIO.write('.studio/dumps/gear_stats.json', out);
  JsonIO.write('kubejs/exported/modpack_studio_gear.json', out);

  // Best-effort runtime damage type registry export
  const dtIds = [];
  try {
    if (server && server.registryAccess) {
      const regAccess = server.registryAccess();
      const Registries = Java.loadClass('net.minecraft.core.registries.Registries');
      const regOpt = regAccess.registry(Registries.DAMAGE_TYPE);
      if (regOpt && regOpt.isPresent()) {
        const reg = regOpt.get();
        reg.keySet().forEach(k => dtIds.push(String(k)));
      }
    }
  } catch (e) {}
  if (dtIds.length > 0) {
    JsonIO.write('.studio/dumps/damage_types.json', dtIds);
    JsonIO.write('kubejs/exported/modpack_studio_damage_types.json', dtIds);
  }
  return { gearCount: out.length, damageCount: dtIds.length };
}

ServerEvents.commandRegistry(event => {
  const { commands: Commands } = event;
  event.register(
    Commands.literal('modpackstudio_dump_gear')
      .requires(src => src.hasPermission(2))
      .executes(ctx => {
        const res = modpackStudioCollectAndWrite(ctx.source.server);
        ctx.source.sendSuccess(
          Text.of('Exported ' + res.gearCount + ' gear items and ' + res.damageCount + ' damage types.'),
          false
        );
        return res.gearCount;
      })
  );
});

ServerEvents.loaded(event => {
  try {
    const marker = JsonIO.read('kubejs/exported/modpack_studio_autodump.json');
    if (marker && marker.run) {
      const res = modpackStudioCollectAndWrite(event.server);
      console.info('[MODPACK_STUDIO_DUMP_COMPLETE] gear=' + res.gearCount + ' damage=' + res.damageCount);
      try {
        if (event.server && typeof event.server.stop === 'function') {
          event.server.stop();
        } else if (event.server && typeof event.server.halt === 'function') {
          event.server.halt(false);
        }
      } catch (e) {}
    }
  } catch (e) {}
});
"#;
    fs::write(&target, script)?;
    Ok(rel.to_string())
}

/// Automatically boots a headless server in the background (with no console window),
/// triggers the one-shot KubeJS gear & damage type dumper on `ServerEvents.loaded`,
/// stops the server, cleans up the trigger marker, and returns the updated BalanceAuditReport.
pub fn run_headless_gear_dump(
    workspace_dir: &Path,
    server_jar: &Path,
    java_bin: Option<&str>,
    timeout_secs: u64,
) -> Result<HeadlessDumpResult> {
    if !server_jar.is_file() {
        return Err(CoreError::Other(format!(
            "Server jar not found: {}",
            server_jar.display()
        )));
    }

    let java = java_bin
        .map(ToString::to_string)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| detect_java_installations().into_iter().next().map(|j| j.path))
        .ok_or_else(|| {
            CoreError::Other(
                "No Java runtime found. Install Java in Settings -> Java Runtimes.".to_string(),
            )
        })?;

    // Ensure dumper script & one-shot trigger marker are present
    write_kubejs_gear_dumper(workspace_dir)?;
    let exported_dir = workspace_dir.join("kubejs").join("exported");
    fs::create_dir_all(&exported_dir)?;
    let marker_path = exported_dir.join("modpack_studio_autodump.json");
    fs::write(&marker_path, r#"{"run":true}"#)?;

    let eula = workspace_dir.join("eula.txt");
    if !eula.exists() {
        fs::write(&eula, "eula=true\n")?;
    }

    let start = Instant::now();
    let mut cmd = Command::new(&java);
    cmd.args(["-Xmx2G", "-jar"])
        .arg(server_jar)
        .arg("nogui")
        .current_dir(workspace_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = fs::remove_file(&marker_path);
            return Err(e.into());
        }
    };

    let stdout = child.stdout.take();
    let mut saw_dump_marker = false;
    let mut saw_server_done = false;
    let mut reason = "Server exited before completing dump (verify KubeJS is installed in mods/).".to_string();

    if let Some(out) = stdout {
        let reader = BufReader::new(out);
        for line in reader.lines().map_while(std::result::Result::ok) {
            if line.contains("[MODPACK_STUDIO_DUMP_COMPLETE]") {
                saw_dump_marker = true;
                reason = "Automatic headless dump completed cleanly.".to_string();
                let _ = child.kill();
                break;
            }
            if line.contains("Done (") && line.contains("For help, type") {
                saw_server_done = true;
                // Give KubeJS 1.5s to flush JSON if ServerEvents.loaded ran just after Done
                std::thread::sleep(Duration::from_millis(1500));
                let _ = child.kill();
                break;
            }
            if start.elapsed() > Duration::from_secs(timeout_secs) {
                reason = format!("Timed out after {timeout_secs}s waiting for headless server dump.");
                let _ = child.kill();
                break;
            }
        }
    }

    let _ = child.wait();
    // Always remove one-shot trigger so normal gameplay never triggers auto-dump
    let _ = fs::remove_file(&marker_path);

    let gear_dump_file = exported_dir.join("modpack_studio_gear.json");
    let dt_dump_file = exported_dir.join("modpack_studio_damage_types.json");
    let dumped_gear_count = fs::read_to_string(&gear_dump_file)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).ok())
        .map(|v| v.len())
        .unwrap_or(0);
    let dumped_damage_types = fs::read_to_string(&dt_dump_file)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).ok())
        .map(|v| v.len())
        .unwrap_or(0);

    let success = saw_dump_marker || (saw_server_done && dumped_gear_count > 0);
    if !success && saw_server_done && dumped_gear_count == 0 {
        reason = "Server booted cleanly, but KubeJS did not emit a dump (make sure KubeJS is installed in this pack).".to_string();
    }

    let report = scan_balance_audit(workspace_dir);
    Ok(HeadlessDumpResult {
        success,
        duration_secs: start.elapsed().as_secs(),
        dumped_gear_count,
        dumped_damage_types,
        reason,
        report,
    })
}

/// Fully automatic 1-click headless gear & damage type dump:
/// 1. Ensures matching Java runtime (auto-downloads Eclipse Temurin if missing)
/// 2. Downloads & caches the pack's Fabric/NeoForge/Forge/Quilt server JAR in an isolated runner dir
/// 3. Links the pack's enabled mods + auto-adds KubeJS (only inside the isolated runner if absent)
/// 4. Boots headless silently (`CREATE_NO_WINDOW`), dumps gear & damage types, stops server,
///    and copies exported JSON back into `<workspace>/kubejs/exported/`.
pub async fn run_auto_headless_gear_dump(
    workspace_dir: &Path,
    preferred_java: Option<&str>,
    timeout_secs: u64,
) -> Result<HeadlessDumpResult> {
    let manifest = PackManifest::load(workspace_dir)?;
    let java_bin = ensure_java_for_mc(&manifest.mc_version, preferred_java).await?;
    let prepared = ensure_managed_server(&manifest.mc_version, manifest.loader, &java_bin).await?;

    // Sync pack's enabled mods/*.jar into isolated runner mods/ (never modifies user's mods/)
    let runner_mods = prepared.runner_dir.join("mods");
    if runner_mods.exists() {
        let _ = fs::remove_dir_all(&runner_mods);
    }
    fs::create_dir_all(&runner_mods)?;

    let user_mods = workspace_dir.join("mods");
    if let Ok(entries) = fs::read_dir(&user_mods) {
        for entry in entries.flatten() {
            let p = entry.path();
            let is_jar = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("jar"))
                .unwrap_or(false);
            if !is_jar {
                continue;
            }
            let dest = runner_mods.join(entry.file_name());
            if fs::hard_link(&p, &dest).is_err() {
                let _ = fs::copy(&p, &dest);
            }
        }
    }

    // Auto-ensure KubeJS + deps inside the isolated runner mods/
    ensure_kubejs_in_runner_mods(&runner_mods, &manifest.mc_version, manifest.loader).await?;

    // Copy user's config/ into runner so config-driven weapon/armor tweaks are reflected
    let user_config = workspace_dir.join("config");
    let runner_config = prepared.runner_dir.join("config");
    if user_config.is_dir() {
        let _ = copy_dir_recursive(&user_config, &runner_config);
    }

    // Write one-shot dump script + trigger marker inside isolated runner
    write_kubejs_gear_dumper(&prepared.runner_dir)?;
    let runner_exported = prepared.runner_dir.join("kubejs").join("exported");
    fs::create_dir_all(&runner_exported)?;
    let marker_path = runner_exported.join("modpack_studio_autodump.json");
    fs::write(&marker_path, r#"{"run":true}"#)?;

    let workspace_owned = workspace_dir.to_path_buf();
    let runner_dir = prepared.runner_dir.clone();
    let launch_args = prepared.launch_args.clone();
    let java_owned = prepared.java_bin.clone();

    tokio::task::spawn_blocking(move || {
        let start = Instant::now();
        let mut cmd = Command::new(&java_owned);
        cmd.args(&launch_args)
            .current_dir(&runner_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = fs::remove_file(&marker_path);
                return Err(e.into());
            }
        };

        let stdout = child.stdout.take();
        let mut saw_dump_marker = false;
        let mut saw_server_done = false;
        let mut reason =
            "Managed headless server exited before completing dump.".to_string();

        if let Some(out) = stdout {
            let reader = BufReader::new(out);
            for line in reader.lines().map_while(std::result::Result::ok) {
                if line.contains("[MODPACK_STUDIO_DUMP_COMPLETE]") {
                    saw_dump_marker = true;
                    reason = "Automatic 1-click headless dump completed cleanly.".to_string();
                    let _ = child.kill();
                    break;
                }
                if line.contains("Done (") && line.contains("For help, type") {
                    saw_server_done = true;
                    std::thread::sleep(Duration::from_millis(1500));
                    let _ = child.kill();
                    break;
                }
                if start.elapsed() > Duration::from_secs(timeout_secs) {
                    reason = format!(
                        "Timed out after {timeout_secs}s waiting for managed server dump."
                    );
                    let _ = child.kill();
                    break;
                }
            }
        }

        let _ = child.wait();
        let _ = fs::remove_file(&marker_path);

        // Copy exported JSON back into user's workspace (`.studio/dumps/` + legacy `kubejs/exported/`)
        let ws_dumps = workspace_owned.join(".studio").join("dumps");
        let _ = fs::create_dir_all(&ws_dumps);
        let ws_exported = workspace_owned.join("kubejs").join("exported");
        let _ = fs::create_dir_all(&ws_exported);
        let mut dumped_gear_count = 0usize;
        let mut dumped_damage_types = 0usize;

        let runner_gear = runner_dir.join(".studio").join("dumps").join("gear_stats.json");
        let runner_gear = if runner_gear.is_file() {
            runner_gear
        } else {
            runner_exported.join("modpack_studio_gear.json")
        };
        if runner_gear.is_file() {
            let _ = fs::copy(&runner_gear, ws_dumps.join("gear_stats.json"));
            let _ = fs::copy(&runner_gear, ws_exported.join("modpack_studio_gear.json"));
            dumped_gear_count = fs::read_to_string(&runner_gear)
                .ok()
                .and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).ok())
                .map(|v| v.len())
                .unwrap_or(0);
        }
        let runner_dt = runner_dir.join(".studio").join("dumps").join("damage_types.json");
        let runner_dt = if runner_dt.is_file() {
            runner_dt
        } else {
            runner_exported.join("modpack_studio_damage_types.json")
        };
        if runner_dt.is_file() {
            let _ = fs::copy(&runner_dt, ws_dumps.join("damage_types.json"));
            let _ = fs::copy(
                &runner_dt,
                ws_exported.join("modpack_studio_damage_types.json"),
            );
            dumped_damage_types = fs::read_to_string(&runner_dt)
                .ok()
                .and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).ok())
                .map(|v| v.len())
                .unwrap_or(0);
        }

        let success = saw_dump_marker || (saw_server_done && dumped_gear_count > 0);
        cleanup_runner_temp_files(&runner_dir);
        let report = scan_balance_audit(&workspace_owned);
        Ok(HeadlessDumpResult {
            success,
            duration_secs: start.elapsed().as_secs(),
            dumped_gear_count,
            dumped_damage_types,
            reason,
            report,
        })
    })
    .await
    .map_err(|e| CoreError::Other(e.to_string()))?
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &target)?;
        } else {
            let _ = fs::copy(&p, &target);
        }
    }
    Ok(())
}

/// Generates a unified damage type tag JSON (and optional KubeJS normalization script)
/// so multiple overlapping elemental damage types can be handled as one canonical family.
pub fn write_damage_type_unification(
    workspace_dir: &Path,
    family: &str,
    damage_type_ids: &[String],
    include_kubejs_hook: bool,
) -> Result<Vec<String>> {
    let clean_family: String = family
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let _ = create_snapshot(workspace_dir, &format!("pre_unify_{clean_family}"));
    let tag_rel = format!("kubejs/data/c/tags/damage_type/{clean_family}.json");
    let tag_path = workspace_dir.join(&tag_rel);
    if let Some(parent) = tag_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let values: Vec<serde_json::Value> = damage_type_ids
        .iter()
        .map(|id| {
            serde_json::json!({
                "id": id,
                "required": false
            })
        })
        .collect();
    let tag_json = serde_json::json!({
        "replace": false,
        "values": values
    });
    fs::write(&tag_path, serde_json::to_string_pretty(&tag_json)?)?;
    let mut written = vec![tag_rel];

    if include_kubejs_hook {
        let hook_rel = format!("kubejs/server_scripts/unify_damage_{clean_family}.js");
        let hook_path = workspace_dir.join(&hook_rel);
        if let Some(parent) = hook_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let ids_js = damage_type_ids
            .iter()
            .map(|id| format!("  '{id}'"))
            .collect::<Vec<_>>()
            .join(",\n");
        let hook_script = format!(
            r#"// Generated by Modpack Studio — Unified `{clean_family}` Damage Family
// Matches all overlapping `{clean_family}` damage types across mods via tag `#modpack_studio:is_{clean_family}`.

const UNIFIED_{upper}_TYPES = new Set([
{ids_js}
]);

// Example: apply consistent scaling/resistance across all unified `{clean_family}` damage types.
EntityEvents.hurt(event => {{
  const typeId = String(event.source.typeId || '');
  if (!UNIFIED_{upper}_TYPES.has(typeId)) return;
  // Adjust multiplier (1.0 = unchanged, 0.8 = 20% nerf across all `{clean_family}` damage types)
  // event.damage = event.damage * 1.0;
}});
"#,
            upper = clean_family.to_uppercase()
        );
        fs::write(&hook_path, hook_script)?;
        written.push(hook_rel);
    }

    Ok(written)
}

/// Appends a KubeJS `ItemEvents.modification` balance patch for a weapon or armor piece.
pub fn write_gear_balance_patch(
    workspace_dir: &Path,
    item_id: &str,
    attack_damage: Option<f64>,
    attack_speed: Option<f64>,
    armor: Option<f64>,
    toughness: Option<f64>,
    durability: Option<u32>,
) -> Result<String> {
    let _ = create_snapshot(workspace_dir, "pre_balance_patch");
    let rel = "kubejs/server_scripts/balance_gear_overrides.js";
    let target = workspace_dir.join(rel);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut lines = Vec::new();
    if let Some(dmg) = attack_damage {
        lines.push(format!("    item.attackDamage = {dmg};"));
    }
    if let Some(spd) = attack_speed {
        lines.push(format!("    item.attackSpeed = {spd};"));
    }
    if let Some(arm) = armor {
        lines.push(format!("    item.armorProtection = {arm};"));
    }
    if let Some(tough) = toughness {
        lines.push(format!("    item.armorToughness = {tough};"));
    }
    if let Some(dur) = durability {
        lines.push(format!("    item.maxDamage = {dur};"));
    }

    let block = format!(
        "\nItemEvents.modification(event => {{\n  event.modify('{item_id}', item => {{\n{}\n  }});\n}});\n",
        lines.join("\n")
    );

    let mut existing = fs::read_to_string(&target).unwrap_or_else(|_| {
        "// Generated by Modpack Studio — Weapon & Armor Balance Patches\n".to_string()
    });
    existing.push_str(&block);
    fs::write(&target, existing)?;
    Ok(rel.to_string())
}

fn scan_zip_archive(
    archive_path: &Path,
    source_name: &str,
    gear_map: &mut BTreeMap<String, GearEntry>,
    damage_map: &mut BTreeMap<String, DamageTypeEntry>,
    damage_tags: &mut HashMap<String, BTreeSet<String>>,
    lang_names: &mut HashMap<String, String>,
) -> bool {
    let Ok(file) = fs::File::open(archive_path) else {
        return false;
    };
    let Ok(mut zip) = ZipArchive::new(file) else {
        return false;
    };

    for i in 0..zip.len() {
        let Ok(mut entry) = zip.by_index(i) else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");

        // 1. Damage types: data/<ns>/damage_type/<id>.json
        if let Some((ns, id_path)) = parse_data_json_path(&name, "damage_type") {
            if let Some(text) = read_zip_text(&mut entry, 65_536) {
                parse_damage_type_json(ns, id_path, source_name, &text, damage_map);
            }
            continue;
        }

        // 2. Damage type tags: data/<ns>/tags/damage_type/<tag>.json
        if let Some((ns, tag_path)) = parse_data_json_path(&name, "tags/damage_type")
            .or_else(|| parse_data_json_path(&name, "tags/damage_types"))
        {
            if let Some(text) = read_zip_text(&mut entry, 65_536) {
                parse_damage_tag_json(ns, tag_path, &text, damage_tags);
            }
            continue;
        }

        // 3. Localization: assets/<ns>/lang/en_us.json
        if name.starts_with("assets/") && name.ends_with("/lang/en_us.json") {
            if let Some(text) = read_zip_text(&mut entry, 512_000) {
                if let Ok(map) = serde_json::from_str::<HashMap<String, serde_json::Value>>(&text) {
                    for (k, v) in map {
                        if let Some(rest) = k.strip_prefix("item.") {
                            if let Some((ns, item)) = rest.split_once('.') {
                                if let Some(label) = v.as_str() {
                                    lang_names
                                        .entry(format!("{ns}:{item}"))
                                        .or_insert_with(|| label.to_string());
                                }
                            }
                        }
                    }
                }
            }
            continue;
        }

        // 4. Item tags: data/<ns>/tags/item(s)/*.json
        if let Some((_, tag_path)) = parse_data_json_path(&name, "tags/item")
            .or_else(|| parse_data_json_path(&name, "tags/items"))
        {
            if let Some((kind, slot)) = classify_item_tag(tag_path) {
                if let Some(text) = read_zip_text(&mut entry, 131_072) {
                    parse_gear_tag_json(kind, slot, source_name, &text, gear_map);
                }
            }
            continue;
        }

        // 5. Item models: assets/<ns>/models/item/<item>.json
        if let Some((ns, item_path)) = parse_assets_item_model(&name) {
            if ns != "minecraft" {
                if let Some((kind, slot)) = classify_gear_name(item_path) {
                    let full_id = format!("{ns}:{item_path}");
                    gear_map.entry(full_id.clone()).or_insert_with(|| GearEntry {
                        item_id: full_id,
                        display_name: humanize_id(item_path),
                        mod_id: ns.to_string(),
                        source_jar: source_name.to_string(),
                        kind: kind.to_string(),
                        slot: slot.to_string(),
                        attack_damage: None,
                        attack_speed: None,
                        dps: None,
                        armor: None,
                        toughness: None,
                        knockback_resistance: None,
                        durability: None,
                        stat_source: "tag_discovery".to_string(),
                        outlier_level: "unknown".to_string(),
                        outlier_reason: None,
                        z_score: None,
                        pct_vs_netherite: None,
                    });
                }
            }
            continue;
        }

        // 6. Data-driven 1.21+ recipe attribute components: data/<ns>/recipe(s)/*.json
        if parse_data_json_path(&name, "recipe").is_some()
            || parse_data_json_path(&name, "recipes").is_some()
        {
            if let Some(text) = read_zip_text(&mut entry, 65_536) {
                if text.contains("attribute_modifiers") {
                    parse_recipe_components(source_name, &text, gear_map);
                }
            }
        }
    }

    true
}

fn scan_data_dir(
    data_dir: &Path,
    source_name: &str,
    gear_map: &mut BTreeMap<String, GearEntry>,
    damage_map: &mut BTreeMap<String, DamageTypeEntry>,
    damage_tags: &mut HashMap<String, BTreeSet<String>>,
) {
    let Ok(ns_entries) = fs::read_dir(data_dir) else {
        return;
    };
    for ns_entry in ns_entries.flatten() {
        let ns_path = ns_entry.path();
        if !ns_path.is_dir() {
            continue;
        }
        let Some(ns) = ns_path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };

        // Damage types
        let dt_dir = ns_path.join("damage_type");
        if dt_dir.is_dir() {
            for file in collect_json_files(&dt_dir) {
                if let Ok(rel) = file.strip_prefix(&dt_dir) {
                    let id_path = rel
                        .with_extension("")
                        .to_string_lossy()
                        .replace('\\', "/");
                    if let Ok(text) = fs::read_to_string(&file) {
                        parse_damage_type_json(ns, &id_path, source_name, &text, damage_map);
                    }
                }
            }
        }

        // Damage type tags
        for sub in ["tags/damage_type", "tags/damage_types"] {
            let tag_dir = ns_path.join(sub);
            if tag_dir.is_dir() {
                for file in collect_json_files(&tag_dir) {
                    if let Ok(rel) = file.strip_prefix(&tag_dir) {
                        let tag_path = rel
                            .with_extension("")
                            .to_string_lossy()
                            .replace('\\', "/");
                        if let Ok(text) = fs::read_to_string(&file) {
                            parse_damage_tag_json(ns, &tag_path, &text, damage_tags);
                        }
                    }
                }
            }
        }

        // Recipe components
        for sub in ["recipe", "recipes"] {
            let rec_dir = ns_path.join(sub);
            if rec_dir.is_dir() {
                for file in collect_json_files(&rec_dir) {
                    if let Ok(text) = fs::read_to_string(&file) {
                        if text.contains("attribute_modifiers") {
                            parse_recipe_components(source_name, &text, gear_map);
                        }
                    }
                }
            }
        }
    }
}

fn collect_json_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            out.extend(collect_json_files(&p));
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("json"))
            .unwrap_or(false)
        {
            out.push(p);
        }
    }
    out
}

fn read_zip_text<R: Read>(entry: &mut R, max_bytes: u64) -> Option<String> {
    let mut buf = String::new();
    entry.take(max_bytes).read_to_string(&mut buf).ok()?;
    Some(buf)
}

fn parse_data_json_path<'a>(name: &'a str, category: &str) -> Option<(&'a str, &'a str)> {
    let rest = name.strip_prefix("data/")?;
    let (ns, after_ns) = rest.split_once('/')?;
    let prefix = format!("{category}/");
    let sub = after_ns.strip_prefix(&prefix)?;
    let stem = sub.strip_suffix(".json")?;
    Some((ns, stem))
}

fn parse_assets_item_model(name: &str) -> Option<(&str, &str)> {
    let rest = name.strip_prefix("assets/")?;
    let (ns, after_ns) = rest.split_once('/')?;
    let sub = after_ns.strip_prefix("models/item/")?;
    let stem = sub.strip_suffix(".json")?;
    // Skip nested variant models like `bow_pulling_0`
    if stem.contains('/') || stem.contains("pulling") || stem.contains("blocking") {
        return None;
    }
    Some((ns, stem))
}

fn parse_damage_type_json(
    ns: &str,
    id_path: &str,
    source: &str,
    text: &str,
    damage_map: &mut BTreeMap<String, DamageTypeEntry>,
) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return;
    };
    let full_id = format!("{ns}:{id_path}");
    let message_id = v
        .get("message_id")
        .and_then(|m| m.as_str())
        .unwrap_or(id_path)
        .to_string();
    let scaling = v
        .get("scaling")
        .and_then(|s| s.as_str())
        .unwrap_or("when_caused_by_living_non_player")
        .to_string();
    let effects = v
        .get("effects")
        .and_then(|e| e.as_str())
        .map(|s| s.to_string());
    let exhaustion = v.get("exhaustion").and_then(|e| e.as_f64()).unwrap_or(0.0);

    damage_map.insert(
        full_id.clone(),
        DamageTypeEntry {
            id: full_id,
            mod_id: ns.to_string(),
            source: source.to_string(),
            message_id,
            scaling,
            effects,
            exhaustion,
            tags: Vec::new(),
            family: "other".to_string(),
        },
    );
}

fn parse_damage_tag_json(
    ns: &str,
    tag_path: &str,
    text: &str,
    damage_tags: &mut HashMap<String, BTreeSet<String>>,
) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return;
    };
    let Some(values) = v.get("values").and_then(|a| a.as_array()) else {
        return;
    };
    let tag_label = format!("#{ns}:{tag_path}");
    for item in values {
        let id_opt = item
            .as_str()
            .or_else(|| item.get("id").and_then(|s| s.as_str()));
        if let Some(id) = id_opt {
            if !id.starts_with('#') {
                damage_tags
                    .entry(id.to_string())
                    .or_default()
                    .insert(tag_label.clone());
            }
        }
    }
}

fn parse_gear_tag_json(
    kind: &str,
    slot: &str,
    source: &str,
    text: &str,
    gear_map: &mut BTreeMap<String, GearEntry>,
) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return;
    };
    let Some(values) = v.get("values").and_then(|a| a.as_array()) else {
        return;
    };
    for item in values {
        let id_opt = item
            .as_str()
            .or_else(|| item.get("id").and_then(|s| s.as_str()));
        let Some(id) = id_opt else { continue };
        if id.starts_with('#') || !id.contains(':') {
            continue;
        }
        let (mod_id, item_path) = split_id(id);
        if mod_id == "minecraft" {
            continue;
        }
        gear_map.entry(id.to_string()).or_insert_with(|| GearEntry {
            item_id: id.to_string(),
            display_name: humanize_id(item_path),
            mod_id: mod_id.to_string(),
            source_jar: source.to_string(),
            kind: kind.to_string(),
            slot: slot.to_string(),
            attack_damage: None,
            attack_speed: None,
            dps: None,
            armor: None,
            toughness: None,
            knockback_resistance: None,
            durability: None,
            stat_source: "tag_discovery".to_string(),
            outlier_level: "unknown".to_string(),
            outlier_reason: None,
            z_score: None,
            pct_vs_netherite: None,
        });
    }
}

fn parse_recipe_components(
    source: &str,
    text: &str,
    gear_map: &mut BTreeMap<String, GearEntry>,
) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return;
    };
    let Some(result) = v.get("result") else {
        return;
    };
    let Some(item_id) = result
        .get("id")
        .or_else(|| result.get("item"))
        .and_then(|s| s.as_str())
    else {
        return;
    };
    let Some(components) = result.get("components").and_then(|c| c.as_object()) else {
        return;
    };

    let mut dmg: Option<f64> = None;
    let mut spd: Option<f64> = None;
    let mut arm: Option<f64> = None;
    let mut tough: Option<f64> = None;
    let durability = components
        .get("minecraft:max_damage")
        .and_then(|d| d.as_u64())
        .map(|d| d as u32);

    if let Some(mods) = components
        .get("minecraft:attribute_modifiers")
        .and_then(|m| m.as_array().or_else(|| m.get("modifiers").and_then(|a| a.as_array())))
    {
        for m in mods {
            let attr = m
                .get("type")
                .or_else(|| m.get("attribute"))
                .and_then(|a| a.as_str())
                .unwrap_or("");
            let amount = m.get("amount").and_then(|a| a.as_f64());
            let Some(val) = amount else { continue };
            if attr.ends_with("attack_damage") {
                dmg = Some(val + 1.0); // player base attack damage is 1.0
            } else if attr.ends_with("attack_speed") {
                spd = Some((4.0 + val).max(0.1)); // player base attack speed is 4.0
            } else if attr.ends_with("armor_toughness") {
                tough = Some(val);
            } else if attr.ends_with("armor") {
                arm = Some(val);
            }
        }
    }

    if dmg.is_none() && arm.is_none() && tough.is_none() {
        return;
    }

    let (mod_id, item_path) = split_id(item_id);
    let (kind, slot) = classify_gear_name(item_path).unwrap_or_else(|| {
        if arm.is_some() {
            ("armor", "chestplate")
        } else {
            ("weapon", "sword")
        }
    });

    let entry = gear_map.entry(item_id.to_string()).or_insert_with(|| GearEntry {
        item_id: item_id.to_string(),
        display_name: humanize_id(item_path),
        mod_id: mod_id.to_string(),
        source_jar: source.to_string(),
        kind: kind.to_string(),
        slot: slot.to_string(),
        attack_damage: None,
        attack_speed: None,
        dps: None,
        armor: None,
        toughness: None,
        knockback_resistance: None,
        durability: None,
        stat_source: "recipe_component".to_string(),
        outlier_level: "unknown".to_string(),
        outlier_reason: None,
        z_score: None,
        pct_vs_netherite: None,
    });
    if dmg.is_some() {
        entry.attack_damage = dmg;
    }
    if spd.is_some() {
        entry.attack_speed = spd;
    }
    if arm.is_some() {
        entry.armor = arm;
    }
    if tough.is_some() {
        entry.toughness = tough;
    }
    if durability.is_some() {
        entry.durability = durability;
    }
    entry.stat_source = "recipe_component".to_string();
}

fn seed_vanilla_baselines(gear_map: &mut BTreeMap<String, GearEntry>) {
    let baselines = [
        ("minecraft:iron_sword", "Iron Sword (Baseline)", "weapon", "sword", Some(6.0), Some(1.6), None, None, Some(250)),
        ("minecraft:diamond_sword", "Diamond Sword (Baseline)", "weapon", "sword", Some(7.0), Some(1.6), None, None, Some(1561)),
        ("minecraft:netherite_sword", "Netherite Sword (Baseline)", "weapon", "sword", Some(8.0), Some(1.6), None, None, Some(2031)),
        ("minecraft:netherite_axe", "Netherite Axe (Baseline)", "weapon", "axe", Some(10.0), Some(1.0), None, None, Some(2031)),
        ("minecraft:netherite_helmet", "Netherite Helmet (Baseline)", "armor", "helmet", None, None, Some(3.0), Some(3.0), Some(407)),
        ("minecraft:netherite_chestplate", "Netherite Chestplate (Baseline)", "armor", "chestplate", None, None, Some(8.0), Some(3.0), Some(592)),
        ("minecraft:netherite_leggings", "Netherite Leggings (Baseline)", "armor", "leggings", None, None, Some(6.0), Some(3.0), Some(555)),
        ("minecraft:netherite_boots", "Netherite Boots (Baseline)", "armor", "boots", None, None, Some(3.0), Some(3.0), Some(481)),
    ];
    for (id, name, kind, slot, dmg, spd, arm, tough, dur) in baselines {
        gear_map.insert(
            id.to_string(),
            GearEntry {
                item_id: id.to_string(),
                display_name: name.to_string(),
                mod_id: "minecraft".to_string(),
                source_jar: "vanilla".to_string(),
                kind: kind.to_string(),
                slot: slot.to_string(),
                attack_damage: dmg,
                attack_speed: spd,
                dps: None,
                armor: arm,
                toughness: tough,
                knockback_resistance: None,
                durability: dur,
                stat_source: "vanilla_baseline".to_string(),
                outlier_level: "normal".to_string(),
                outlier_reason: None,
                z_score: None,
                pct_vs_netherite: None,
            },
        );
    }
}

fn mean_and_std(values: &[f64]) -> (f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0);
    }
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    let var = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n;
    (mean, var.sqrt())
}

fn evaluate_outlier(entry: &GearEntry) -> (&'static str, Option<String>) {
    if entry.kind == "weapon" {
        if let Some(dps) = entry.dps {
            if dps >= 26.0 {
                return (
                    "extreme",
                    Some(format!("{:.1} DPS ({:.1}x Netherite 12.8 DPS)", dps, dps / 12.8)),
                );
            }
            if dps >= 18.0 {
                return (
                    "high",
                    Some(format!("{:.1} DPS ({:.1}x Netherite 12.8 DPS)", dps, dps / 12.8)),
                );
            }
        }
        if let Some(dmg) = entry.attack_damage {
            if dmg >= 16.0 {
                return (
                    "extreme",
                    Some(format!("{:.1} dmg ({:.1}x Netherite 8.0)", dmg, dmg / 8.0)),
                );
            }
            if dmg >= 11.5 {
                return (
                    "high",
                    Some(format!("{:.1} dmg ({:.1}x Netherite 8.0)", dmg, dmg / 8.0)),
                );
            }
            return ("normal", None);
        }
        return ("unknown", None);
    }

    // Armor evaluation normalized by slot vs Netherite
    let baseline_armor = match entry.slot.as_str() {
        "chestplate" => 8.0,
        "leggings" => 6.0,
        "helmet" | "boots" => 3.0,
        _ => 5.0,
    };
    if let Some(arm) = entry.armor {
        let ratio = arm / baseline_armor;
        if ratio >= 1.9 {
            return (
                "extreme",
                Some(format!(
                    "{:.1} armor ({:.1}x Netherite {} {:.0})",
                    arm, ratio, entry.slot, baseline_armor
                )),
            );
        }
        if ratio >= 1.35 {
            return (
                "high",
                Some(format!(
                    "{:.1} armor ({:.1}x Netherite {} {:.0})",
                    arm, ratio, entry.slot, baseline_armor
                )),
            );
        }
        if let Some(t) = entry.toughness {
            if t >= 6.0 {
                return (
                    "high",
                    Some(format!("{:.1} toughness (2x+ Netherite 3.0)", t)),
                );
            }
        }
        return ("normal", None);
    }
    ("unknown", None)
}

fn outlier_rank(level: &str) -> u8 {
    match level {
        "extreme" => 3,
        "high" => 2,
        "normal" => 1,
        _ => 0,
    }
}

fn classify_damage_family(id: &str, message_id: &str, tags: &[String]) -> &'static str {
    let hay = format!("{} {} {}", id, message_id, tags.join(" ")).to_lowercase();
    if contains_any(&hay, &["void", "out_of_world", "abyss", "ender", "end_"]) {
        return "void";
    }
    if contains_any(
        &hay,
        &["dark", "shadow", "unholy", "eldritch", "wither", "necrotic", "curse", "soul", "dread", "nightmare"],
    ) {
        return "dark";
    }
    if contains_any(
        &hay,
        &["lightning", "thunder", "shock", "electric", "volt", "spark", "storm"],
    ) {
        return "lightning";
    }
    if contains_any(
        &hay,
        &["holy", "radiant", "divine", "sacred", "smite", "celestial", "light_magic", "solar"],
    ) {
        return "holy";
    }
    if contains_any(
        &hay,
        &["fire", "flame", "burn", "lava", "magma", "inferno", "scorch", "heat", "pyro", "blaz"],
    ) {
        return "fire";
    }
    if contains_any(&hay, &["ice", "frost", "freez", "cold", "chill", "cryo", "blizzard", "snow"]) {
        return "ice";
    }
    if contains_any(
        &hay,
        &["poison", "venom", "toxic", "acid", "plague", "bleed", "rot", "blight"],
    ) {
        return "poison";
    }
    if contains_any(&hay, &["magic", "arcane", "spell", "mana", "psychic", "sonic", "evocation"]) {
        return "magic";
    }
    if contains_any(
        &hay,
        &["slash", "pierce", "blunt", "arrow", "trident", "player_attack", "mob_attack", "explosion", "kinetic"],
    ) {
        return "physical";
    }
    "other"
}

fn classify_item_tag(tag_path: &str) -> Option<(&'static str, &'static str)> {
    let t = tag_path.to_lowercase();
    if t.ends_with("swords") || t.ends_with("sword") {
        return Some(("weapon", "sword"));
    }
    if t.ends_with("axes") || t.ends_with("axe") {
        return Some(("weapon", "axe"));
    }
    if t.contains("melee_weapon") || t.ends_with("weapons") || t.ends_with("daggers") || t.ends_with("spears") {
        return Some(("weapon", "heavy"));
    }
    if t.ends_with("bows") || t.ends_with("crossbows") || t.contains("ranged_weapon") {
        return Some(("weapon", "ranged"));
    }
    if t.contains("head_armor") || t.ends_with("helmets") {
        return Some(("armor", "helmet"));
    }
    if t.contains("chest_armor") || t.ends_with("chestplates") {
        return Some(("armor", "chestplate"));
    }
    if t.contains("leg_armor") || t.ends_with("leggings") {
        return Some(("armor", "leggings"));
    }
    if t.contains("foot_armor") || t.ends_with("boots") {
        return Some(("armor", "boots"));
    }
    None
}

fn classify_gear_name(item_path: &str) -> Option<(&'static str, &'static str)> {
    let s = item_path.to_lowercase();
    // Filter out crafting parts, ingots, templates, trims, spawn eggs, and blocks
    if contains_any(
        &s,
        &[
            "_ingot", "_nugget", "_block", "_ore", "_dust", "_shard", "_template", "_trim",
            "spawn_egg", "_handle", "_hilt", "_upgrade", "_smithing", "_banner", "_pattern",
            "_stand", "_horse_armor", "music_disc",
        ],
    ) {
        return None;
    }

    // Armor pieces
    if ends_or_token(&s, &["helmet", "helm", "hat", "crown", "hood", "cap", "mask", "visor"]) {
        return Some(("armor", "helmet"));
    }
    if ends_or_token(&s, &["chestplate", "cuirass", "tunic", "robe", "robes", "vest", "breastplate", "hauberk"]) {
        return Some(("armor", "chestplate"));
    }
    if ends_or_token(&s, &["leggings", "greaves", "pants", "trousers", "legging", "kilt"]) {
        return Some(("armor", "leggings"));
    }
    if ends_or_token(&s, &["boots", "boot", "shoes", "sandals", "sabatons"]) {
        return Some(("armor", "boots"));
    }

    // Weapons
    if ends_or_token(&s, &["sword", "blade", "katana", "rapier", "cutlass", "scimitar", "sabre", "saber", "dagger", "knife"]) {
        return Some(("weapon", "sword"));
    }
    if ends_or_token(&s, &["battleaxe", "greataxe", "waraxe", "axe", "hatchet"]) {
        return Some(("weapon", "axe"));
    }
    if ends_or_token(
        &s,
        &["greatsword", "claymore", "halberd", "glaive", "spear", "lance", "scythe", "hammer", "warhammer", "mace", "club", "flail", "trident"],
    ) {
        return Some(("weapon", "heavy"));
    }
    if ends_or_token(&s, &["bow", "longbow", "shortbow", "crossbow", "gun", "rifle", "pistol", "musket"]) {
        return Some(("weapon", "ranged"));
    }
    if ends_or_token(&s, &["staff", "wand", "scepter", "spellbook", "grimoire"]) {
        return Some(("weapon", "magic"));
    }
    None
}

fn ends_or_token(s: &str, tokens: &[&str]) -> bool {
    tokens.iter().any(|t| {
        s == *t
            || s.ends_with(&format!("_{t}"))
            || s.starts_with(&format!("{t}_"))
            || s.contains(&format!("_{t}_"))
    })
}

fn contains_any(hay: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| hay.contains(n))
}

fn split_id(id: &str) -> (&str, &str) {
    id.split_once(':').unwrap_or(("minecraft", id))
}

fn humanize_id(item_path: &str) -> String {
    item_path
        .split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;

    #[test]
    fn scans_jar_gear_outliers_and_overlapping_damage_types() {
        let dir = tempdir().unwrap();
        let mods = dir.path().join("mods");
        fs::create_dir_all(&mods).unwrap();

        // Create mod A jar with an OP sword recipe + dark damage type
        let jar_a = mods.join("mod_a.jar");
        {
            let file = fs::File::create(&jar_a).unwrap();
            let mut z = zip::ZipWriter::new(file);
            let opts = SimpleFileOptions::default();

            z.start_file("data/mod_a/damage_type/shadow_bolt.json", opts).unwrap();
            z.write_all(br#"{"message_id":"shadow_bolt","exhaustion":0.1,"scaling":"always"}"#)
                .unwrap();

            z.start_file("data/mod_a/recipe/god_sword.json", opts).unwrap();
            z.write_all(
                br#"{
                  "type": "minecraft:crafting_shaped",
                  "result": {
                    "id": "mod_a:god_sword",
                    "components": {
                      "minecraft:max_damage": 5000,
                      "minecraft:attribute_modifiers": [
                        {"type": "minecraft:generic.attack_damage", "amount": 25.0},
                        {"type": "minecraft:generic.attack_speed", "amount": -2.0}
                      ]
                    }
                  }
                }"#,
            )
            .unwrap();
            z.finish().unwrap();
        }

        // Create mod B jar with a second overlapping dark damage type
        let jar_b = mods.join("mod_b.jar");
        {
            let file = fs::File::create(&jar_b).unwrap();
            let mut z = zip::ZipWriter::new(file);
            let opts = SimpleFileOptions::default();

            z.start_file("data/mod_b/damage_type/eldritch_curse.json", opts).unwrap();
            z.write_all(br#"{"message_id":"eldritch_curse","exhaustion":0.2,"scaling":"always"}"#)
                .unwrap();
            z.finish().unwrap();
        }

        let report = scan_balance_audit(dir.path());
        assert_eq!(report.scanned_jars, 2);
        assert!(report.outlier_count >= 1);

        let god_sword = report
            .gear
            .iter()
            .find(|g| g.item_id == "mod_a:god_sword")
            .expect("god_sword should be found");
        assert_eq!(god_sword.outlier_level, "extreme");
        assert_eq!(god_sword.attack_damage, Some(26.0));

        let dark_family = report
            .damage_families
            .iter()
            .find(|f| f.family == "dark")
            .expect("dark family should exist");
        assert_eq!(dark_family.count, 2);
        assert_eq!(dark_family.mod_count, 2);
        assert!(dark_family.overlap_warning);

        // Verify unification writer
        let files = write_damage_type_unification(
            dir.path(),
            "dark",
            &dark_family.damage_type_ids,
            true,
        )
        .unwrap();
        assert_eq!(files.len(), 2);
        assert!(dir.path().join(&files[0]).is_file());
        assert!(dir.path().join(&files[1]).is_file());
    }
}
