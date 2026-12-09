use crate::bisect::{run_auto_bisect, ModDependencyDag};
use crate::config_editor::{
    audit_keybinds, list_config_files, parse_config_file, patch_config_key,
    promote_serverconfig_to_default, scan_config_scopes, ConfigValue,
};
use crate::curseforge::unified_search;
use crate::diagnostics_suite::{diagnose_workspace, run_diagnostic_suites};
use crate::error::Result;
use crate::export::lint_publish_compliance;
use crate::forensics::{analyze_log_tier1, build_tier2_ai_bundle};
use crate::ftb_quests_i18n::{extract_ftb_quests_i18n, preview_ftb_quests_i18n};
use crate::java::run_auto_smoke_test;
use crate::manifest::{PackLock, PackManifest};
use crate::model::{ModLoader, Side};
use crate::rcon::send_localhost_rcon;
use crate::settings::AppSettings;
use crate::snapshot::{create_snapshot, list_snapshots, rollback_snapshot};
use crate::sync::{
    add_curseforge_mod, add_modrinth_mod, remove_mod, set_mod_pin, set_mod_side, toggle_mod,
    update_all_mods,
};
use crate::tweaker::{
    scan_tweaker_workbench_with_base, tweak_ban_item, tweak_disable_placed_feature,
    tweak_modify_loot_table,
    tweak_override_tag, tweak_remove_recipe, tweak_unify_damage_types, tweak_unify_material,
};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::str::FromStr;

/// Run a newline-delimited JSON-RPC 2.0 Model Context Protocol (`mcp`) server over stdio.
pub async fn run_stdio_server(workspace_dir: &Path) -> Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        let id = req.get("id").cloned();
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or(json!({}));

        // Notifications have no `id` and expect no response
        let Some(req_id) = id else {
            continue;
        };

        let response = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "modpack-studio",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "tools": tool_definitions()
                }
            }),
            "tools/call" => {
                let tool_name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let result_text = execute_tool(workspace_dir, tool_name, &args).await;
                json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "content": [{ "type": "text", "text": result_text }]
                    }
                })
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            }),
        };

        writeln!(stdout, "{}", serde_json::to_string(&response)?)?;
        stdout.flush()?;
    }

    Ok(())
}

pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "pack_inspect",
            "description": "Read pack.toml, index.toml, hard-dependency DAG, active mod list, and workspace diagnostics.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "mod_manage",
            "description": "Search Modrinth/CurseForge, add/remove/pin mods, toggle enabled or client/server side, and run packwiz-compatible updates.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["search", "add", "remove", "pin", "toggle", "side", "update"]
                    },
                    "query": { "type": "string" },
                    "mod_id": { "type": "string" },
                    "platform": { "type": "string", "enum": ["modrinth", "curseforge"] },
                    "side": { "type": "string", "enum": ["client", "server", "both"] },
                    "pin": { "type": "string" },
                    "enabled": { "type": "boolean" },
                    "dry_run": { "type": "boolean" },
                    "mc_version": { "type": "string" },
                    "loader": { "type": "string" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "config_patch",
            "description": "List configs, read parsed typed keys, patch a typed key, scan/promote serverconfig scopes, or audit keybind conflicts (auto-snapshots before writes).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["list", "read", "patch", "sync_scopes", "promote_scope", "audit_keybinds"]
                    },
                    "relative_path": { "type": "string" },
                    "key_path": { "type": "string" },
                    "value": {},
                    "save_name": { "type": "string" },
                    "filename": { "type": "string" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "publish_lint",
            "description": "Run Pre-Publish License & Modrinth Compliance Linter before exporting (.mrpack, curseforge, server).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target_format": { "type": "string", "enum": ["mrpack", "curseforge", "server"] }
                }
            }
        },
        {
            "name": "tweaker_run",
            "description": "Scan the SHA-256 cached JAR index across all 6 Tweaking Workbench lenses (recipes, tags, worldgen, loot, rpg, raw) or generate non-destructive KubeJS/datapack patches.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["scan", "remove_recipe", "unify", "ban_item", "override_tag", "disable_feature", "modify_loot", "unify_damage"]
                    },
                    "recipe_id": { "type": "string" },
                    "material": { "type": "string" },
                    "canonical_mod": { "type": "string" },
                    "target_mode": { "type": "string", "enum": ["kubejs", "almost_unified"] },
                    "item_id": { "type": "string" },
                    "category": { "type": "string" },
                    "tag_id": { "type": "string" },
                    "values": { "type": "array", "items": { "type": "string" } },
                    "feature_id": { "type": "string" },
                    "table_id": { "type": "string" },
                    "loot_action": { "type": "string", "enum": ["remove", "scale"] },
                    "weight_multiplier": { "type": "number" },
                    "family": { "type": "string" },
                    "damage_type_ids": { "type": "array", "items": { "type": "string" } },
                    "dry_run": { "type": "boolean" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "bisect_crash",
            "description": "Run headless smoke test (`mode: \"smoke\"`) or dependency-aware automated crash bisection (`mode: \"bisect\"`) and return structured diagnostics + culprit mod.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mode": { "type": "string", "enum": ["smoke", "bisect"] },
                    "timeout_secs": { "type": "integer" }
                }
            }
        },
        {
            "name": "snapshot_rollback",
            "description": "List available pre-edit snapshots or restore a specific snapshot by ID.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "restore"] },
                    "snapshot_id": { "type": "string" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "diagnostics_run",
            "description": "Run automated diagnostic suites (lint, scripts, stress, parity) and return structured issues with culprit mod, file path, line, and suggested fix.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "suites": {
                        "type": "array",
                        "items": { "type": "string", "enum": ["lint", "scripts", "stress", "parity", "all"] }
                    },
                    "mspt_threshold": { "type": "number" }
                }
            }
        },
        {
            "name": "forensics_parse_log",
            "description": "Tier 1 deterministic log/crash forensics: attribute culprit mod, matched failure signature, and implicated file/line.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "log_path": { "type": "string" }
                }
            }
        },
        {
            "name": "forensics_analyze_deep",
            "description": "Tier 2 AI-integration deep forensics: multi-log correlated timeline, Mixin collision matrix, suspect .pw.toml manifests, and sliced config/KubeJS code context.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "log_path": { "type": "string" },
                    "max_tokens": { "type": "integer" }
                }
            }
        },
        {
            "name": "rcon_command",
            "description": "Send `/reload` or a console command strictly to a local 127.0.0.1 Minecraft test server over RCON.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "command": { "type": "string" },
                    "port": { "type": "integer" },
                    "password": { "type": "string" }
                }
            }
        },
        {
            "name": "quests_extract_i18n",
            "description": "Preview or extract hardcoded FTB Quests .snbt strings into en_us.json/en_us.snbt with pre-edit snapshot and translation coverage matrix.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["preview", "extract"] }
                }
            }
        }
    ])
}

pub async fn execute_tool(workspace_dir: &Path, name: &str, args: &Value) -> String {
    match name {
        "pack_inspect" | "pack_status" => match PackManifest::load(workspace_dir) {
            Ok(manifest) => {
                let lock =
                    PackLock::load_or_empty(workspace_dir, &manifest.mc_version, manifest.loader)
                        .ok();
                let mods_dir = workspace_dir.join("mods");
                let jars: Vec<String> = std::fs::read_dir(&mods_dir)
                    .ok()
                    .map(|entries| {
                        entries
                            .flatten()
                            .filter_map(|e| {
                                let n = e.file_name().to_string_lossy().to_string();
                                if n.ends_with(".jar") { Some(n) } else { None }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let dag = ModDependencyDag::from_mods_dir(&mods_dir, &jars);
                let diags = diagnose_workspace(workspace_dir);
                serde_json::to_string_pretty(&json!({
                    "workspace": workspace_dir.display().to_string(),
                    "manifest": manifest,
                    "locked_mods": lock.map(|l| l.locked_mods).unwrap_or_default(),
                    "dependency_graph": dag.hard_deps,
                    "diagnostics": diags,
                }))
                .unwrap_or_default()
            }
            Err(e) => format!("No pack.toml loaded: {e}"),
        },
        "mod_manage" => handle_mod_manage(workspace_dir, args).await,
        "config_patch" => handle_config_patch(workspace_dir, args),
        "publish_lint" => {
            let target = args
                .get("target_format")
                .and_then(|v| v.as_str())
                .unwrap_or("mrpack");
            match lint_publish_compliance(workspace_dir, target) {
                Ok(report) => serde_json::to_string_pretty(&report).unwrap_or_default(),
                Err(e) => format!("Publish lint error: {e}"),
            }
        }
        "tweaker_run" | "audit_run" => handle_tweaker_run(workspace_dir, args),
        "bisect_crash" => {
            let mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("smoke");
            let timeout = args
                .get("timeout_secs")
                .and_then(|v| v.as_u64())
                .unwrap_or(180);
            if mode == "bisect" {
                match run_auto_bisect(workspace_dir, None, timeout).await {
                    Ok(res) => serde_json::to_string_pretty(&res).unwrap_or_default(),
                    Err(e) => format!("Auto-bisect failed: {e}"),
                }
            } else {
                match run_auto_smoke_test(workspace_dir, None, timeout).await {
                    Ok(res) => serde_json::to_string_pretty(&res).unwrap_or_default(),
                    Err(e) => format!("Smoke test failed: {e}"),
                }
            }
        }
        "snapshot_rollback" => {
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("list");
            match action {
                "list" => match list_snapshots(workspace_dir) {
                    Ok(snaps) => serde_json::to_string_pretty(&snaps).unwrap_or_default(),
                    Err(e) => format!("Error listing snapshots: {e}"),
                },
                "restore" => {
                    let Some(id) = args.get("snapshot_id").and_then(|v| v.as_str()) else {
                        return "Missing required `snapshot_id`.".to_string();
                    };
                    match rollback_snapshot(workspace_dir, id).await {
                        Ok(info) => serde_json::to_string_pretty(&info).unwrap_or_default(),
                        Err(e) => format!("Rollback failed: {e}"),
                    }
                }
                other => format!("Unknown snapshot_rollback action: {other}"),
            }
        }
        "diagnostics_run" => {
            let suites: Vec<String> = args
                .get("suites")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(ToString::to_string))
                        .collect()
                })
                .unwrap_or_else(|| vec!["all".to_string()]);
            let threshold = args
                .get("mspt_threshold")
                .and_then(|v| v.as_f64())
                .unwrap_or(50.0);
            let report = run_diagnostic_suites(workspace_dir, &suites, threshold);
            serde_json::to_string_pretty(&report).unwrap_or_default()
        }
        "forensics_parse_log" => {
            let log_path = args.get("log_path").and_then(|v| v.as_str());
            match analyze_log_tier1(workspace_dir, log_path) {
                Ok(report) => serde_json::to_string_pretty(&report).unwrap_or_default(),
                Err(e) => format!("Forensics Tier 1 error: {e}"),
            }
        }
        "forensics_analyze_deep" => {
            let log_path = args.get("log_path").and_then(|v| v.as_str());
            let max_tokens = args
                .get("max_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(6000) as usize;
            match build_tier2_ai_bundle(workspace_dir, log_path, max_tokens) {
                Ok(bundle) => serde_json::to_string_pretty(&bundle).unwrap_or_default(),
                Err(e) => format!("Forensics Tier 2 error: {e}"),
            }
        }
        "rcon_command" | "rcon_reload" => {
            let settings = AppSettings::load();
            let cmd = args
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("reload");
            let port = args
                .get("port")
                .and_then(|v| v.as_u64())
                .map(|p| p as u16)
                .unwrap_or(settings.rcon_port);
            let password = args
                .get("password")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .unwrap_or(settings.rcon_password);
            match send_localhost_rcon(port, &password, cmd).await {
                Ok(out) => json!({ "ok": true, "command": cmd, "response": out }).to_string(),
                Err(e) => format!("RCON error: {e}"),
            }
        }
        "quests_extract_i18n" => {
            let action = args
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("preview");
            if action == "extract" {
                match extract_ftb_quests_i18n(workspace_dir, false) {
                    Ok(res) => serde_json::to_string_pretty(&res).unwrap_or_default(),
                    Err(e) => format!("FTB Quests extract error: {e}"),
                }
            } else {
                match preview_ftb_quests_i18n(workspace_dir) {
                    Ok(prev) => serde_json::to_string_pretty(&prev).unwrap_or_default(),
                    Err(e) => format!("FTB Quests preview error: {e}"),
                }
            }
        }
        other => format!("Unknown tool: {other}"),
    }
}

async fn handle_mod_manage(workspace_dir: &Path, args: &Value) -> String {
    let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("");
    match action {
        "search" => {
            let query = args.get("query").and_then(|q| q.as_str()).unwrap_or("");
            let mc = args.get("mc_version").and_then(|m| m.as_str());
            let loader = args
                .get("loader")
                .and_then(|l| l.as_str())
                .and_then(|s| ModLoader::from_str(s).ok());
            match unified_search(query, mc, loader, 10).await {
                Ok(hits) => serde_json::to_string_pretty(&hits).unwrap_or_default(),
                Err(e) => format!("Search error: {e}"),
            }
        }
        "add" => {
            let Some(mod_id) = args.get("mod_id").and_then(|v| v.as_str()) else {
                return "Missing `mod_id`.".to_string();
            };
            let platform = args
                .get("platform")
                .and_then(|v| v.as_str())
                .unwrap_or("modrinth");
            let side = args
                .get("side")
                .and_then(|v| v.as_str())
                .and_then(|s| Side::from_str(s).ok())
                .unwrap_or(Side::Both);
            let pin = args.get("pin").and_then(|v| v.as_str());
            let _ = create_snapshot(workspace_dir, &format!("mcp_add_{mod_id}"));
            let res = if platform.eq_ignore_ascii_case("curseforge") {
                add_curseforge_mod(workspace_dir, mod_id, side).await
            } else {
                add_modrinth_mod(workspace_dir, mod_id, side, pin).await
            };
            match res {
                Ok(out) => serde_json::to_string_pretty(&out).unwrap_or_default(),
                Err(e) => format!("Add failed: {e}"),
            }
        }
        "remove" => {
            let Some(mod_id) = args.get("mod_id").and_then(|v| v.as_str()) else {
                return "Missing `mod_id`.".to_string();
            };
            let _ = create_snapshot(workspace_dir, &format!("mcp_remove_{mod_id}"));
            match remove_mod(workspace_dir, mod_id) {
                Ok(removed) => json!({ "removed": removed, "mod_id": mod_id }).to_string(),
                Err(e) => format!("Remove failed: {e}"),
            }
        }
        "pin" => {
            let Some(mod_id) = args.get("mod_id").and_then(|v| v.as_str()) else {
                return "Missing `mod_id`.".to_string();
            };
            let pin = args.get("pin").and_then(|v| v.as_str()).map(ToString::to_string);
            match set_mod_pin(workspace_dir, mod_id, pin.clone()) {
                Ok(changed) => json!({ "changed": changed, "mod_id": mod_id, "pin": pin }).to_string(),
                Err(e) => format!("Pin failed: {e}"),
            }
        }
        "toggle" => {
            let Some(mod_id) = args.get("mod_id").and_then(|v| v.as_str()) else {
                return "Missing `mod_id`.".to_string();
            };
            let enabled = args.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            match toggle_mod(workspace_dir, mod_id, enabled) {
                Ok(changed) => json!({ "changed": changed, "mod_id": mod_id, "enabled": enabled }).to_string(),
                Err(e) => format!("Toggle failed: {e}"),
            }
        }
        "side" => {
            let Some(mod_id) = args.get("mod_id").and_then(|v| v.as_str()) else {
                return "Missing `mod_id`.".to_string();
            };
            let side = args
                .get("side")
                .and_then(|v| v.as_str())
                .and_then(|s| Side::from_str(s).ok())
                .unwrap_or(Side::Both);
            match set_mod_side(workspace_dir, mod_id, side) {
                Ok(changed) => json!({ "changed": changed, "mod_id": mod_id, "side": side }).to_string(),
                Err(e) => format!("Set side failed: {e}"),
            }
        }
        "update" => {
            let dry_run = args.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(true);
            match update_all_mods(workspace_dir, dry_run).await {
                Ok(items) => serde_json::to_string_pretty(&items).unwrap_or_default(),
                Err(e) => format!("Update failed: {e}"),
            }
        }
        other => format!("Unknown mod_manage action: {other}"),
    }
}

fn handle_tweaker_run(workspace_dir: &Path, args: &Value) -> String {
    let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("scan");
    let dry_run = args.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(false);
    match action {
        "scan" => match scan_tweaker_workbench_with_base(workspace_dir) {
            Ok(report) => serde_json::to_string_pretty(&report).unwrap_or_default(),
            Err(e) => format!("Tweaker scan failed: {e}"),
        },
        "remove_recipe" => {
            let Some(id) = args.get("recipe_id").and_then(|v| v.as_str()) else {
                return "Missing `recipe_id`.".to_string();
            };
            match tweak_remove_recipe(workspace_dir, id, dry_run, false) {
                Ok(p) => serde_json::to_string_pretty(&p).unwrap_or_default(),
                Err(e) => format!("Remove recipe failed: {e}"),
            }
        }
        "unify" => {
            let Some(mat) = args.get("material").and_then(|v| v.as_str()) else {
                return "Missing `material`.".to_string();
            };
            let Some(canon) = args.get("canonical_mod").and_then(|v| v.as_str()) else {
                return "Missing `canonical_mod`.".to_string();
            };
            let mode = args
                .get("target_mode")
                .and_then(|v| v.as_str())
                .unwrap_or("kubejs");
            match tweak_unify_material(workspace_dir, mat, canon, mode, dry_run, false) {
                Ok(p) => serde_json::to_string_pretty(&p).unwrap_or_default(),
                Err(e) => format!("Unify failed: {e}"),
            }
        }
        "ban_item" => {
            let Some(item) = args.get("item_id").and_then(|v| v.as_str()) else {
                return "Missing `item_id`.".to_string();
            };
            match tweak_ban_item(workspace_dir, item, dry_run, false) {
                Ok(p) => serde_json::to_string_pretty(&p).unwrap_or_default(),
                Err(e) => format!("Ban item failed: {e}"),
            }
        }
        "override_tag" => {
            let cat = args
                .get("category")
                .and_then(|v| v.as_str())
                .unwrap_or("tag_item");
            let Some(tag_id) = args.get("tag_id").and_then(|v| v.as_str()) else {
                return "Missing `tag_id`.".to_string();
            };
            let vals: Vec<String> = args
                .get("values")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(ToString::to_string))
                        .collect()
                })
                .unwrap_or_default();
            match tweak_override_tag(workspace_dir, cat, tag_id, &vals, false, dry_run, false) {
                Ok(p) => serde_json::to_string_pretty(&p).unwrap_or_default(),
                Err(e) => format!("Override tag failed: {e}"),
            }
        }
        "disable_feature" => {
            let Some(fid) = args.get("feature_id").and_then(|v| v.as_str()) else {
                return "Missing `feature_id`.".to_string();
            };
            match tweak_disable_placed_feature(workspace_dir, fid, dry_run, false) {
                Ok(p) => serde_json::to_string_pretty(&p).unwrap_or_default(),
                Err(e) => format!("Disable feature failed: {e}"),
            }
        }
        "modify_loot" => {
            let Some(table) = args.get("table_id").and_then(|v| v.as_str()) else {
                return "Missing `table_id`.".to_string();
            };
            let Some(item) = args.get("item_id").and_then(|v| v.as_str()) else {
                return "Missing `item_id`.".to_string();
            };
            let act = args
                .get("loot_action")
                .and_then(|v| v.as_str())
                .unwrap_or("remove");
            let mult = args.get("weight_multiplier").and_then(|v| v.as_f64());
            match tweak_modify_loot_table(workspace_dir, table, item, act, mult, dry_run, false) {
                Ok(p) => serde_json::to_string_pretty(&p).unwrap_or_default(),
                Err(e) => format!("Modify loot failed: {e}"),
            }
        }
        "unify_damage" => {
            let Some(fam) = args.get("family").and_then(|v| v.as_str()) else {
                return "Missing `family`.".to_string();
            };
            let ids: Vec<String> = args
                .get("damage_type_ids")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(ToString::to_string))
                        .collect()
                })
                .unwrap_or_default();
            match tweak_unify_damage_types(workspace_dir, fam, &ids, true, dry_run, false) {
                Ok(p) => serde_json::to_string_pretty(&p).unwrap_or_default(),
                Err(e) => format!("Unify damage failed: {e}"),
            }
        }
        other => format!("Unknown tweaker_run action: {other}"),
    }
}

fn handle_config_patch(workspace_dir: &Path, args: &Value) -> String {
    let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("list");
    match action {
        "list" => match list_config_files(workspace_dir) {
            Ok(files) => serde_json::to_string_pretty(&files).unwrap_or_default(),
            Err(e) => format!("Error listing configs: {e}"),
        },
        "read" => {
            let Some(rel) = args.get("relative_path").and_then(|v| v.as_str()) else {
                return "Missing `relative_path`.".to_string();
            };
            match parse_config_file(workspace_dir, rel) {
                Ok(parsed) => serde_json::to_string_pretty(&parsed).unwrap_or_default(),
                Err(e) => format!("Error reading config: {e}"),
            }
        }
        "patch" => {
            let Some(rel) = args.get("relative_path").and_then(|v| v.as_str()) else {
                return "Missing `relative_path`.".to_string();
            };
            let Some(key_path) = args.get("key_path").and_then(|v| v.as_str()) else {
                return "Missing `key_path`.".to_string();
            };
            let Some(raw_val) = args.get("value") else {
                return "Missing `value`.".to_string();
            };
            let Some(cv) = json_value_to_config_value(raw_val) else {
                return "Unsupported config value type.".to_string();
            };
            match patch_config_key(workspace_dir, rel, key_path, cv) {
                Ok(updated) => serde_json::to_string_pretty(&updated).unwrap_or_default(),
                Err(e) => format!("Config patch failed: {e}"),
            }
        }
        "sync_scopes" => match scan_config_scopes(workspace_dir) {
            Ok(list) => serde_json::to_string_pretty(&list).unwrap_or_default(),
            Err(e) => format!("Scope scan error: {e}"),
        },
        "promote_scope" => {
            let Some(save_name) = args.get("save_name").and_then(|v| v.as_str()) else {
                return "Missing `save_name`.".to_string();
            };
            let Some(filename) = args.get("filename").and_then(|v| v.as_str()) else {
                return "Missing `filename`.".to_string();
            };
            match promote_serverconfig_to_default(workspace_dir, save_name, filename, false) {
                Ok(target) => json!({ "promoted": target }).to_string(),
                Err(e) => format!("Promote scope error: {e}"),
            }
        }
        "audit_keybinds" => match audit_keybinds(workspace_dir) {
            Ok(report) => serde_json::to_string_pretty(&report).unwrap_or_default(),
            Err(e) => format!("Keybind audit error: {e}"),
        },
        other => format!("Unknown config_patch action: {other}"),
    }
}

fn json_value_to_config_value(v: &Value) -> Option<ConfigValue> {
    match v {
        Value::Bool(b) => Some(ConfigValue::Bool(*b)),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(ConfigValue::Int(i))
            } else {
                n.as_f64().map(ConfigValue::Float)
            }
        }
        Value::String(s) => Some(ConfigValue::String(s.clone())),
        Value::Array(arr) => Some(ConfigValue::List(
            arr.iter()
                .map(|x| x.as_str().map(ToString::to_string).unwrap_or_else(|| x.to_string()))
                .collect(),
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::init_pack;
    use tempfile::tempdir;

    #[tokio::test]
    async fn mcp_pack_inspect_config_patch_and_snapshot_rollback() {
        let dir = tempdir().unwrap();
        init_pack(dir.path(), "McpPack", "1.21.1", ModLoader::Fabric).unwrap();
        std::fs::create_dir_all(dir.path().join("config")).unwrap();
        std::fs::write(
            dir.path().join("config/test.toml"),
            "[balance]\n# Damage multiplier\ndamageScale = 2.0\n",
        )
        .unwrap();

        let inspect = execute_tool(dir.path(), "pack_inspect", &json!({})).await;
        assert!(inspect.contains("McpPack"));

        let patched = execute_tool(
            dir.path(),
            "config_patch",
            &json!({
                "action": "patch",
                "relative_path": "config/test.toml",
                "key_path": "balance.damageScale",
                "value": 1.0
            }),
        )
        .await;
        assert!(patched.contains("1.0"));

        // Verify snapshot was created before config_patch write
        let snaps_json = execute_tool(
            dir.path(),
            "snapshot_rollback",
            &json!({ "action": "list" }),
        )
        .await;
        let snaps: Vec<Value> = serde_json::from_str(&snaps_json).unwrap();
        assert!(!snaps.is_empty());

        // Restore snapshot and confirm config reverted to 2.0
        let snap_id = snaps[0]["id"].as_str().unwrap();
        let _ = execute_tool(
            dir.path(),
            "snapshot_rollback",
            &json!({ "action": "restore", "snapshot_id": snap_id }),
        )
        .await;
        let raw = std::fs::read_to_string(dir.path().join("config/test.toml")).unwrap();
        assert!(raw.contains("damageScale = 2.0"));
    }
}
