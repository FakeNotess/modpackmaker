use clap::{Parser, Subcommand};
use modpack_core::adopt::adopt_workspace;
use modpack_core::bisect::{bisect_mods, run_auto_bisect_with_oracle, BisectOracle};
use modpack_core::config_editor::{
    audit_keybinds, promote_serverconfig_to_default, scan_config_scopes,
};
use modpack_core::curseforge::unified_search;
use modpack_core::diagnostics_suite::{diagnose_workspace, run_diagnostic_suites};
use modpack_core::export::{
    export_curseforge_zip, export_mrpack, export_server_pack, lint_publish_compliance,
};
use modpack_core::forensics::{analyze_log_tier1, build_tier2_ai_bundle};
use modpack_core::ftb_quests_i18n::{extract_ftb_quests_i18n, preview_ftb_quests_i18n};
use modpack_core::java::{detect_java_installations, run_server_smoke_test};
use modpack_core::manifest::{init_pack, PackLock, PackManifest};
use modpack_core::mcp::run_stdio_server;
use modpack_core::model::{ModLoader, Side};
use modpack_core::rcon::send_localhost_rcon;
use modpack_core::settings::AppSettings;
use modpack_core::snapshot::{create_snapshot, list_snapshots, rollback_snapshot};
use modpack_core::sync::{
    add_curseforge_mod, add_modrinth_mod, prune_orphan_mods, remove_mod, sync_mods_dir, toggle_mod,
    update_all_mods,
};
use modpack_core::tweaker::{scan_tweaker_workbench_with_base, tweak_unify_material};
use modpack_core::workspace::detect_launcher_instances;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "modpack", version, about = "Modpack Studio IDE & CLI")]
struct Cli {
    /// Target modpack / launcher instance directory (defaults to current directory)
    #[arg(short = 'C', long, global = true)]
    dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Initialize a new packwiz-compatible pack.toml + index.toml in the target directory
    Init {
        #[arg(long)]
        name: String,
        #[arg(long)]
        mc: String,
        #[arg(long)]
        loader: ModLoader,
    },
    /// Scan an existing launcher folder's mods/ and adopt recognized mods into pack.toml
    Adopt {
        #[arg(long)]
        name: String,
        #[arg(long)]
        mc: String,
        #[arg(long)]
        loader: ModLoader,
    },
    /// Search Modrinth (and CurseForge when CURSEFORGE_API_KEY is set)
    Search {
        query: String,
        #[arg(long)]
        mc: Option<String>,
        #[arg(long)]
        loader: Option<ModLoader>,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Add a mod (and required dependencies) to the pack and sync to mods/
    Add {
        mod_id: String,
        #[arg(long, default_value = "modrinth")]
        platform: String,
        #[arg(long, default_value = "both")]
        side: Side,
        #[arg(long)]
        pin: Option<String>,
    },
    /// Remove a mod from pack.toml, index.toml, and mods/
    Remove { mod_id: String },
    /// Update all unpinned Modrinth mods (use --dry-run to preview)
    Update {
        #[arg(long)]
        dry_run: bool,
    },
    /// Enable or disable a mod (.jar <-> .jar.disabled)
    Toggle {
        mod_id: String,
        #[arg(long)]
        enable: bool,
    },
    /// Download any missing .jar files from index.toml into mods/
    Sync,
    /// Export the pack as a side-aware .mrpack or CurseForge .zip archive
    Export {
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long, default_value = "mrpack")]
        format: String,
        #[arg(long, default_value = "both")]
        side: Side,
        /// Run Pre-Publish License & Modrinth Compliance Linter before exporting
        #[arg(long)]
        check_compliance: bool,
        /// Force export even when blocking compliance errors are found
        #[arg(long)]
        force: bool,
    },
    /// Config utilities (`sync-scopes` for serverconfig -> defaultconfigs, `audit-keybinds`)
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Tweaking Workbench CLI (`scan`, `unify`, `worldgen`, `loot`, `rpg`)
    Tweak {
        #[command(subcommand)]
        action: TweakAction,
    },
    /// Send commands (e.g. `reload`) to a local 127.0.0.1 Minecraft server over RCON
    Rcon {
        #[command(subcommand)]
        action: RconAction,
    },
    /// FTB Quests localization utilities (`extract-i18n`)
    Quests {
        #[command(subcommand)]
        action: QuestsAction,
    },
    /// Run automated diagnostic suites (`lint`, `scripts`, `stress`, `parity`, `all`) or a headless server smoke test
    Test {
        /// Diagnostic suite name: lint | scripts | stress | parity | all
        suite: Option<String>,
        #[arg(long)]
        server_jar: Option<PathBuf>,
        #[arg(long)]
        java: Option<String>,
        #[arg(long, default_value_t = 120)]
        timeout: u64,
        #[arg(long, default_value_t = 50.0)]
        mspt_threshold: f64,
    },
    /// Automatically binary-search mods/ using a Symptom Oracle (`crash`, `regex`, `mspt`, `id`)
    Bisect {
        #[arg(long)]
        server_jar: Option<PathBuf>,
        #[arg(long, default_value = "crash")]
        oracle: String,
        #[arg(long)]
        pattern: Option<String>,
        #[arg(long, default_value_t = 45.0)]
        max_mspt: f64,
        #[arg(long)]
        target_id: Option<String>,
        #[arg(long)]
        java: Option<String>,
        #[arg(long, default_value_t = 180)]
        timeout: u64,
    },
    /// Two-Tier Log & Crash Forensics (`parse` for Tier 1, `ai-bundle` for Tier 2 JSON)
    Forensics {
        #[command(subcommand)]
        action: ForensicsAction,
    },
    /// Remove orphaned dependency libraries no longer required by any enabled mod
    Prune,
    /// Start the built-in Model Context Protocol (MCP) stdio server
    Mcp,
    /// Manage pre-edit snapshots (create / list)
    Snapshot {
        #[command(subcommand)]
        action: SnapshotAction,
    },
    /// Roll back pack.toml, index.toml, and mods/ to a saved snapshot ID
    Rollback { snapshot_id: String },
    /// Check workspace health and list detected launcher instances
    Doctor,
}

#[derive(Subcommand)]
enum RconAction {
    /// Send `/reload` to local 127.0.0.1 test server
    Reload {
        #[arg(long)]
        port: Option<u16>,
        #[arg(long)]
        password: Option<String>,
    },
    /// Send an arbitrary console command to local 127.0.0.1 test server
    Send {
        command: String,
        #[arg(long)]
        port: Option<u16>,
        #[arg(long)]
        password: Option<String>,
    },
}

#[derive(Subcommand)]
enum QuestsAction {
    /// Extract hardcoded FTB Quests .snbt strings into en_us.json / en_us.snbt and show coverage
    ExtractI18n {
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        skip_snapshot: bool,
    },
}

#[derive(Subcommand)]
enum TweakAction {
    /// Scan all 6 Tweaking Workbench lenses via SHA-256 cached JAR index
    Scan,
    /// Generate material unification script or Almost Unified config
    Unify {
        material: String,
        #[arg(long)]
        canonical_mod: String,
        #[arg(long, default_value = "kubejs")]
        mode: String,
    },
    /// Inspect worldgen structure_set salt collisions & placed ore features
    Worldgen,
    /// Reverse-lookup an item ID across all indexed loot tables
    Loot { item_id: String },
    /// Inspect RPG gear outliers and elemental damage type overlaps
    Rpg,
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Scan saves/*/serverconfig against defaultconfigs/ and optionally promote all
    SyncScopes {
        #[arg(long)]
        promote_all: bool,
    },
    /// Run modifier-aware keybind conflict audit on options.txt & defaultoptions
    AuditKeybinds,
}

#[derive(Subcommand)]
enum ForensicsAction {
    /// Tier 1 deterministic culprit attribution for a crash report or latest.log
    Parse {
        log_path: Option<String>,
    },
    /// Tier 2 deep correlated JSON bundle for AI agents (headless CLI/MCP only)
    AiBundle {
        log_path: Option<String>,
        #[arg(long, default_value_t = 6000)]
        max_tokens: usize,
    },
}

#[derive(Subcommand)]
enum SnapshotAction {
    /// Create a named snapshot
    Create {
        #[arg(default_value = "manual")]
        label: String,
    },
    /// List available snapshots
    List,
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let dir = cli
        .dir
        .unwrap_or_else(|| std::env::current_dir().expect("failed to get cwd"));

    if let Err(err) = run(cli.command, &dir).await {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}

async fn run(command: Commands, dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    match command {
        Commands::Init { name, mc, loader } => {
            let manifest = init_pack(dir, name, mc, loader)?;
            println!(
                "Initialized `{}` (MC {} / {}) in {}",
                manifest.name,
                manifest.mc_version,
                manifest.loader,
                dir.display()
            );
        }
        Commands::Adopt { name, mc, loader } => {
            let outcome = adopt_workspace(dir, &name, &mc, loader).await?;
            println!(
                "Adopted {} mods into pack.toml ({} unrecognized jars left untouched)",
                outcome.adopted_count,
                outcome.unrecognized_files.len()
            );
            for f in outcome.unrecognized_files {
                println!("  ? unrecognized: {f}");
            }
        }
        Commands::Search {
            query,
            mc,
            loader,
            limit,
        } => {
            let hits = unified_search(&query, mc.as_deref(), loader, limit).await?;
            if hits.is_empty() {
                println!("No mods found for `{query}`.");
            } else {
                for hit in hits {
                    println!(
                        "- [{}] {} ({}) [{} downloads]\n  {}",
                        hit.platform, hit.name, hit.slug, hit.downloads, hit.summary
                    );
                }
            }
        }
        Commands::Add {
            mod_id,
            platform,
            side,
            pin,
        } => {
            let _ = create_snapshot(dir, &format!("pre_add_{mod_id}"));
            let outcome = if platform.eq_ignore_ascii_case("curseforge") {
                add_curseforge_mod(dir, &mod_id, side).await?
            } else {
                add_modrinth_mod(dir, &mod_id, side, pin.as_deref()).await?
            };
            for m in &outcome.added {
                println!("+ Added {} {} ({})", m.name, m.version_number, m.filename);
            }
            for s in &outcome.skipped_existing {
                println!("= Already locked: {s}");
            }
        }
        Commands::Remove { mod_id } => {
            let _ = create_snapshot(dir, &format!("pre_remove_{mod_id}"));
            if remove_mod(dir, &mod_id)? {
                println!("- Removed `{mod_id}`");
            } else {
                println!("Mod `{mod_id}` was not in pack.toml");
            }
        }
        Commands::Update { dry_run } => {
            let items = update_all_mods(dir, dry_run).await?;
            if items.is_empty() {
                println!("All mods are up to date.");
            } else {
                for item in items {
                    if item.pinned {
                        println!("= {} (pinned at {})", item.name, item.from_version);
                    } else if dry_run {
                        println!(
                            "~ {} {} -> {} (dry-run)",
                            item.name, item.from_version, item.to_version
                        );
                    } else {
                        println!(
                            "^ Updated {} {} -> {}",
                            item.name, item.from_version, item.to_version
                        );
                    }
                }
            }
        }
        Commands::Toggle { mod_id, enable } => {
            if toggle_mod(dir, &mod_id, enable)? {
                println!(
                    "Mod `{mod_id}` is now {}",
                    if enable { "enabled" } else { "disabled" }
                );
            } else {
                println!("Mod `{mod_id}` not found in pack");
            }
        }
        Commands::Sync => {
            let manifest = PackManifest::load(dir)?;
            let lock = PackLock::load_or_empty(dir, &manifest.mc_version, manifest.loader)?;
            let downloaded = sync_mods_dir(dir, &lock).await?;
            println!(
                "Synced mods/ ({downloaded} downloaded, {} total)",
                lock.locked_mods.len()
            );
        }
        Commands::Export {
            output,
            format,
            side,
            check_compliance,
            force,
        } => {
            if check_compliance || output.is_none() {
                let report = lint_publish_compliance(dir, &format)?;
                println!(
                    "Compliance ({}): {} blocking error(s), {} warning(s)",
                    report.target_format, report.blocking_errors, report.warnings
                );
                for issue in &report.issues {
                    println!(
                        "  [{}] [{}] {}",
                        issue.severity.to_uppercase(),
                        issue.category,
                        issue.message
                    );
                }
                if report.blocking_errors > 0 && !force {
                    return Err("Export blocked by compliance errors (pass --force to override)."
                        .into());
                }
                if output.is_none() {
                    return Ok(());
                }
            }
            let out_path = output.ok_or("Missing --output path")?;
            let outcome = if format.eq_ignore_ascii_case("curseforge")
                || format.eq_ignore_ascii_case("zip")
            {
                export_curseforge_zip(dir, &out_path, side)?
            } else if format.eq_ignore_ascii_case("server") {
                export_server_pack(dir, &out_path)?
            } else {
                export_mrpack(dir, &out_path, side)?
            };
            println!(
                "Exported {} ({} mods, {} override files)",
                outcome.output_path, outcome.mod_count, outcome.override_files
            );
        }
        Commands::Config { action } => match action {
            ConfigAction::SyncScopes { promote_all } => {
                let entries = scan_config_scopes(dir)?;
                if entries.is_empty() {
                    println!("All saves/*/serverconfig files are in sync with defaultconfigs/.");
                } else {
                    println!("Found {} out-of-sync serverconfig file(s):", entries.len());
                    for e in &entries {
                        println!("  [{}] {} -> {}", e.status, e.source_rel_path, e.target_rel_path);
                        if promote_all {
                            let target =
                                promote_serverconfig_to_default(dir, &e.save_name, &e.filename, false)?;
                            println!("    Promoted -> {target}");
                        }
                    }
                }
            }
            ConfigAction::AuditKeybinds => {
                let report = audit_keybinds(dir)?;
                println!(
                    "Keybind audit: {} active binding(s), {} conflict(s)",
                    report.total_bindings,
                    report.conflicts.len()
                );
                for c in &report.conflicts {
                    let names: Vec<&str> = c.bindings.iter().map(|b| b.action_id.as_str()).collect();
                    println!("  CONFLICT [{}]: {}", c.combo, names.join(", "));
                }
            }
        },
        Commands::Tweak { action } => match action {
            TweakAction::Scan => {
                let r = scan_tweaker_workbench_with_base(dir)?;
                println!(
                    "JAR Index ({} jars, {} cache hits, {} overrides, MC {} / {}):",
                    r.scanned_jars,
                    r.cache_hits,
                    r.override_entries,
                    r.layout.mc_version,
                    r.layout.common_tag_ns
                );
                println!(
                    "  Recipes: {} total, {} collision(s), {} material unification group(s)",
                    r.recipes.total_recipes,
                    r.recipes.collisions.len(),
                    r.recipes.unification_groups.len()
                );
                println!("  Tags: {}", r.tags.len());
                println!(
                    "  Worldgen: {} structure sets ({} duplicate salts), {} placed features",
                    r.worldgen.structure_sets.len(),
                    r.worldgen.duplicate_salt_count,
                    r.worldgen.placed_features.len()
                );
                println!("  Loot tables: {}", r.loot_tables.len());
                println!(
                    "  RPG: {} gear items ({} outliers), {} overlapping damage families",
                    r.rpg.gear.len(),
                    r.rpg.outlier_count,
                    r.rpg.overlapping_families
                );
            }
            TweakAction::Unify {
                material,
                canonical_mod,
                mode,
            } => {
                let p = tweak_unify_material(dir, &material, &canonical_mod, &mode, false, false)?;
                println!("Wrote unification patch -> {}", p.relative_path);
            }
            TweakAction::Worldgen => {
                let r = scan_tweaker_workbench_with_base(dir)?;
                for s in &r.worldgen.structure_sets {
                    if s.duplicate_salt || s.crowded_warning {
                        println!(
                            "  [{}] {} (salt={:?}, spacing={:?}, sep={:?})",
                            if s.duplicate_salt { "DUP_SALT" } else { "CROWDED" },
                            s.id,
                            s.salt,
                            s.spacing,
                            s.separation
                        );
                    }
                }
            }
            TweakAction::Loot { item_id } => {
                let r = scan_tweaker_workbench_with_base(dir)?;
                let needle = item_id.to_ascii_lowercase();
                for t in &r.loot_tables {
                    for d in &t.drops {
                        if d.item.to_ascii_lowercase().contains(&needle) {
                            println!(
                                "  {} ({}) -> {} (weight={}, rolls={})",
                                t.id, t.source, d.item, d.weight, d.rolls
                            );
                        }
                    }
                }
            }
            TweakAction::Rpg => {
                let r = scan_tweaker_workbench_with_base(dir)?;
                println!(
                    "RPG Audit: {} gear ({} outliers), {} overlapping damage families",
                    r.rpg.gear.len(),
                    r.rpg.outlier_count,
                    r.rpg.overlapping_families
                );
                for f in &r.rpg.damage_families {
                    if f.overlap_warning {
                        println!(
                            "  OVERLAP [{}]: {}",
                            f.family,
                            f.damage_type_ids.join(", ")
                        );
                    }
                }
            }
        },
        Commands::Rcon { action } => {
            let settings = AppSettings::load();
            match action {
                RconAction::Reload { port, password } => {
                    let p = port.unwrap_or(settings.rcon_port);
                    let pw = password.unwrap_or(settings.rcon_password);
                    let resp = send_localhost_rcon(p, &pw, "reload").await?;
                    println!("{}", if resp.is_empty() { "Reloaded." } else { &resp });
                }
                RconAction::Send {
                    command,
                    port,
                    password,
                } => {
                    let p = port.unwrap_or(settings.rcon_port);
                    let pw = password.unwrap_or(settings.rcon_password);
                    let resp = send_localhost_rcon(p, &pw, &command).await?;
                    println!("{resp}");
                }
            }
        }
        Commands::Quests { action } => match action {
            QuestsAction::ExtractI18n {
                dry_run,
                skip_snapshot,
            } => {
                if dry_run {
                    let prev = preview_ftb_quests_i18n(dir)?;
                    println!(
                        "FTB Quests i18n dry-run: {} extractable string(s) across {} file(s) -> {}",
                        prev.total_extractable, prev.files_scanned, prev.target_lang_path
                    );
                    for s in prev.samples.iter().take(15) {
                        println!("  {} = {:?}", s.key, s.original);
                    }
                    for c in &prev.coverage {
                        println!(
                            "  Locale {}: {:.1}% ({}/{} translated, {} missing)",
                            c.locale, c.coverage_pct, c.translated_count, c.total_keys, c.missing_count
                        );
                    }
                } else {
                    let res = extract_ftb_quests_i18n(dir, skip_snapshot)?;
                    println!(
                        "Extracted {} string(s) from {} file(s) -> {}",
                        res.keys_extracted, res.files_updated, res.lang_file_written
                    );
                    for c in &res.coverage {
                        println!(
                            "  Locale {}: {:.1}% ({}/{} translated, {} missing)",
                            c.locale, c.coverage_pct, c.translated_count, c.total_keys, c.missing_count
                        );
                    }
                }
            }
        },
        Commands::Test {
            suite,
            server_jar,
            java,
            timeout,
            mspt_threshold,
        } => {
            if let Some(jar) = server_jar {
                let res = run_server_smoke_test(dir, &jar, java.as_deref(), timeout)?;
                println!(
                    "Smoke Test: {} ({}s) — {}",
                    if res.passed { "PASSED" } else { "FAILED" },
                    res.duration_secs,
                    res.reason
                );
                for d in res.diagnostics {
                    println!("  [{:?}] ({}) {}", d.severity, d.source, d.message);
                }
                if !res.passed {
                    std::process::exit(1);
                }
            } else {
                let target_suite = suite.unwrap_or_else(|| "all".to_string());
                let report = run_diagnostic_suites(dir, &[target_suite], mspt_threshold);
                println!(
                    "Diagnostics [{}]: {} error(s), {} warning(s)",
                    report.suites_run.join(", "),
                    report.error_count,
                    report.warning_count
                );
                for issue in &report.issues {
                    println!(
                        "  [{}] ({}) {} {}",
                        issue.severity.to_uppercase(),
                        issue.suite,
                        issue.file_path.as_deref().unwrap_or(""),
                        issue.message
                    );
                }
                if report.error_count > 0 {
                    std::process::exit(1);
                }
            }
        }
        Commands::Bisect {
            server_jar,
            oracle,
            pattern,
            max_mspt,
            target_id,
            java,
            timeout,
        } => {
            if let Some(jar) = server_jar {
                let res = bisect_mods(dir, &jar, java.as_deref(), timeout)?;
                println!("{} ({} steps)", res.summary, res.steps_taken);
            } else {
                let chosen_oracle = match oracle.to_ascii_lowercase().as_str() {
                    "regex" => BisectOracle::LogRegex {
                        pattern: pattern.unwrap_or_else(|| "Exception".to_string()),
                    },
                    "mspt" => BisectOracle::Mspt { max_mspt },
                    "id" => BisectOracle::MissingId {
                        target_id: target_id.unwrap_or_default(),
                    },
                    _ => BisectOracle::Crash,
                };
                let res =
                    run_auto_bisect_with_oracle(dir, java.as_deref(), timeout, chosen_oracle).await?;
                println!("{} ({} steps)", res.summary, res.steps_taken);
            }
        }
        Commands::Forensics { action } => match action {
            ForensicsAction::Parse { log_path } => {
                let report = analyze_log_tier1(dir, log_path.as_deref())?;
                println!("{}", serde_json::to_string_pretty(&report)?);
            }
            ForensicsAction::AiBundle {
                log_path,
                max_tokens,
            } => {
                let bundle = build_tier2_ai_bundle(dir, log_path.as_deref(), max_tokens)?;
                println!("{}", serde_json::to_string_pretty(&bundle)?);
            }
        },
        Commands::Prune => {
            let removed = prune_orphan_mods(dir)?;
            if removed.is_empty() {
                println!("No orphaned dependency libraries found.");
            } else {
                println!("Pruned {} orphaned library mod(s):", removed.len());
                for name in removed {
                    println!("  - {name}");
                }
            }
        }
        Commands::Mcp => {
            run_stdio_server(dir).await?;
        }
        Commands::Snapshot { action } => match action {
            SnapshotAction::Create { label } => {
                let s = create_snapshot(dir, &label)?;
                println!("Created snapshot {} ({} mods)", s.id, s.mod_count);
            }
            SnapshotAction::List => {
                let items = list_snapshots(dir)?;
                if items.is_empty() {
                    println!("No snapshots yet.");
                } else {
                    for s in items {
                        println!("- {} [{}] ({} mods)", s.id, s.label, s.mod_count);
                    }
                }
            }
        },
        Commands::Rollback { snapshot_id } => {
            let s = rollback_snapshot(dir, &snapshot_id).await?;
            println!("Rolled back to snapshot {} ({} mods)", s.id, s.mod_count);
        }
        Commands::Doctor => {
            let info = modpack_core::app_info();
            println!("{} v{}", info.name, info.version);
            println!("Core: {}", info.core_status);

            match PackManifest::load(dir) {
                Ok(m) => println!(
                    "Workspace: {} (MC {} / {}, {} mods in pack.toml)",
                    m.name,
                    m.mc_version,
                    m.loader,
                    m.mods.len()
                ),
                Err(_) => println!("Workspace: No pack.toml in {}", dir.display()),
            }

            let instances = detect_launcher_instances();
            println!("Detected external launcher instances: {}", instances.len());
            for inst in instances.iter().take(10) {
                println!(
                    "  - [{:?}] {} ({} mods) -> {}",
                    inst.launcher, inst.name, inst.mod_count, inst.path
                );
            }

            let javas = detect_java_installations();
            println!("Detected Java runtimes: {}", javas.len());
            for j in javas {
                println!(
                    "  - Java {} ({}) -> {}",
                    j.major_version
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "?".to_string()),
                    j.version,
                    j.path
                );
            }

            let diags = diagnose_workspace(dir);
            if diags.is_empty() {
                println!("Diagnostics: 0 problems found.");
            } else {
                println!("Diagnostics: {} issue(s) found:", diags.len());
                for d in diags {
                    println!("  [{:?}] ({}) {}", d.severity, d.source, d.message);
                    if let Some(s) = d.suggestion {
                        println!("      -> {s}");
                    }
                }
            }
        }
    }

    Ok(())
}
