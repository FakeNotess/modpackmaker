# Modpack Studio

A native, zero-setup desktop **Modpack Workbench, CLI, and MCP Server** for Minecraft modpack creators. Built with **Rust**, **Tauri v2**, **React 19**, **TypeScript**, **Tailwind CSS v4**, and **Zustand**.

Modpack Studio works directly on your existing launcher instances (**Prism Launcher**, **MultiMC**, **Modrinth App**, **CurseForge**, **ATLauncher**, **FTB App**, **GDLauncher**, and `.minecraft`) without replacing your launcher or your code editor, while standardizing on **`packwiz:1.1.0`** manifests so every modpack stays clean, portable, and Git-friendly.

---

## Table of Contents

- [Key Features](#key-features)
- [Desktop Workbench Overview](#desktop-workbench-overview)
- [6-Lens Tweaking Workbench](#6-lens-tweaking-workbench)
- [Automated Diagnostics, Spark Profiling & Crash Forensics](#automated-diagnostics-spark-profiling--crash-forensics)
- [Zero-Setup Runtime & Packaging](#zero-setup-runtime--packaging)
- [CLI Reference](#cli-reference)
- [MCP Server (AI Agent Integration)](#mcp-server-ai-agent-integration)
- [Project Structure](#project-structure)
- [Building Locally & Creating Installers](#building-locally--creating-installers)
- [Publishing a Public Release](#publishing-a-public-release)
- [Credits & License](#credits--license)

---

## Key Features

- **Unified 6-Page Desktop Shell:** Focused workspace navigation (`Mods`, `Configs`, `Tweaker`, `Testing & Crashes`, `Backups`, `Export & Tools`) with 3 Studio themes (`Graphite & Copper`, `Studio Paper`, `Forest Ink`), Command Palette (`Ctrl+K`), and keyboard shortcuts (`Ctrl+/`).
- **Instant External-App Handoff:** One-click header actions open the workspace or jump directly to a file/line in **VS Code**, **Cursor**, **Zed**, **VSCodium**, **Sublime Text**, or **Notepad++**, launch your Minecraft launcher (**Prism**, **Modrinth App**, **CurseForge**), or open **GitHub Desktop**, **Fork**, **Git Bash**, or **Windows Terminal / PowerShell**.
- **Cross-Platform Mod Management (Modrinth + CurseForge):**
  - Parallel Modrinth + CurseForge search with automatic **cross-platform deduplication**.
  - **Zero-Key CurseForge Support:** Uses the bundled `packwiz` sidecar to search and install CurseForge mods even when no CurseForge API key is configured. If a mod author disables third-party downloads, Modpack Studio opens the **CurseForge Desktop App** directly to that mod (`curseforge://install?addonId=...`).
  - Client/server side tagging, version pinning, orphan library pruning, **MCreator mod badges**, and worldgen/dimension removal safety guards.
- **Visual Config Editor + Scope Sync + Keybind Auditor:**
  - Typed visual controls for TOML, JSON, JSON5, `.properties`, and `options.txt` with inline comments, range/enum constraints, and comment-preserving saves.
  - Detects world-local `saves/*/serverconfig/*.toml` files and promotes them cleanly to `defaultconfigs/`.
  - Audits `options.txt` + mod keybinds for conflicts and exports default keybind patches.
- **Standardized `packwiz:1.1.0` Manifests & Atomic Snapshots:**
  - Generates standard `pack.toml`, SHA-256 `index.toml`, and `mods/*.pw.toml` with app-specific metadata isolated in `.studio/metadata.json`.
  - Every automated file mutation creates an atomic pre-edit snapshot under `.studio/snapshots/` with side-by-side diffs and 1-click rollback.
- **Pre-Publish Compliance & Localization:**
  - **License & Modrinth Compliance Linter** checks ARR/disallowed third-party distribution mods before `.mrpack` / CurseForge `.zip` / Server Pack export.
  - **FTB Quests `.snbt` i18n Extractor** extracts hardcoded quest titles, subtitles, and descriptions into `en_us.json` / `en_us.snbt` with locale coverage reporting and missing-key export.
  - **Version & Loader Migration Assistant** checks mod availability for target MC versions/loaders and generates a migrated workspace with `MIGRATION_REPORT.md`.

---

## Desktop Workbench Overview

| Page | Capabilities |
| :--- | :--- |
| **Mods** | Manage installed mods (enable/disable, side, pin, tags, notes, MCreator badges, dependency drawer), search & install from Modrinth + CurseForge (deduplicated), and manage resource/shader packs. |
| **Configs** | Visual TOML/JSON/JSON5/Properties editor, workspace text search (`Search Pack Files`), `serverconfig/` → `defaultconfigs/` scope promotion banner, and keybind conflict auditor. |
| **Tweaker** | 6-lens non-destructive datapack & KubeJS workbench backed by a SHA-256 cached SQLite index of base Minecraft + installed mod JARs. |
| **Testing & Crashes** | Tier 1 Crash Forensics (drag-and-drop or workspace logs), 1-click Headless Smoke Test, Diagnostic Suites A–E, Isolated Spark + GC Stress Suite over localhost RCON, and DAG Auto-Bisect. |
| **Backups** | Create snapshots, inspect side-by-side mod & config diffs, and roll back in 1 click. |
| **Export & Tools** | Pre-Publish Compliance Linter, `.mrpack`, CurseForge `.zip`, and Server Pack export, `MODLIST.md` / `CHANGELOG.md` generators, Pack Settings, Migration Assistant, and FTB Quests i18n Extractor. |

### Global Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+K` / `Ctrl+Shift+P` | Open Command Palette |
| `Ctrl+,` | Open App Settings (General, External Apps, Java Runtimes, Storage & Cleanup, Credits) |
| `Ctrl+/` | Keyboard Shortcuts Reference |

---

## 6-Lens Tweaking Workbench

Modpack Studio automatically discovers your local base Minecraft client JAR (or fetches Mojang's official `client.jar` with SHA-1 verification into Studio's cache) and indexes `data/minecraft/*`, `assets/minecraft/*`, `mods/*.jar`, cached lockfile JARs, and workspace overrides into a SHA-256 cached SQLite index. All generated patches respect Minecraft **1.20 vs. 1.21+** data layouts (`recipes` vs `recipe`, `loot_tables` vs `loot_table`, `forge:` vs `c:`) via `McDataLayout` and preview unified diffs before writing.

1. **Recipes & Unify:** Browse/search all vanilla & modded recipes, resolve input collisions, unify duplicate ores/ingots (`KubeJS` or `Almost Unified`), replace inputs globally, or ban items (recipes + tags + JEI/EMI hide).
2. **Tags:** Filter Item, Block, Entity, Biome, and Damage Type tags by namespace, inspect contributing JARs, add/remove entries visually, and write managed datapack overrides.
3. **Worldgen:** Inspect all `structure_set` and `placed_feature` definitions (ores, trees, dungeons, geodes), detect duplicate salts and crowded spacing, auto-assign unique salts, tune spacing/separation sliders, or disable features.
4. **Loot Tables:** Browse all Chest, Entity, Gameplay, Archaeology, and Block loot tables (searchable by table ID or dropped item), inspect pools/weights/rolls, and scale or remove drops in 1 click.
5. **Combat & RPG:** Browse vanilla + modded weapons, tools, and armor (with Netherite baseline stats & optional runtime dump Z-scores), patch stats via `ItemEvents.modification`, browse all `damage_type` entries, and unify overlapping elemental families.
6. **Raw Datapack:** Filter every indexed `data/` JSON entry by source JAR and category, preview read-only JSON, and 1-click copy as a managed datapack override into your external editor.

---

## Automated Diagnostics, Spark Profiling & Crash Forensics

- **Diagnostic Suites (A–E):**
  - `lint`: Static pre-flight checks (duplicate mod IDs, missing hard dependencies, client-only mod leaks, JSON/JSON5/TOML/SNBT syntax, `pack_format`, performance mod advisor).
  - `scripts`: KubeJS log scraper, recipe collision checks, and loot table JSON validation.
  - `stress`: Tick-lag / MSPT analysis against configurable thresholds (default `50.0ms`).
  - `parity`: Client vs. server side parity and KubeJS script sync verification.
  - `bisect`: Dependency-aware DAG binary search (`ModDependencyDag`) with 4 Symptom Oracles (`crash`, `regex`, `mspt`, `id`).
- **Isolated Spark + GC Stress Suite:** Runs Spark in an isolated headless runner cache (never modifying your pack's `mods/`), sends chunk-generation/entity-stress commands over localhost-only (`127.0.0.1`) RCON with a per-session random password, and reports TPS/MSPT, JVM GC pauses, and top tick hotspots.
- **Two-Tier Crash Forensics:**
  - **Tier 1 (GUI + CLI + MCP):** Deterministic Rust engine mapping Mixin conflicts, Watchdog hangs, OOM/native crashes, missing deps, and script errors to exact `.pw.toml` mods and file lines.
  - **Tier 2 (CLI & MCP):** Token-budgeted deep AI forensics bundle with correlated multi-log timelines, Mixin collision matrices, suspect `.pw.toml` manifests, and ±30-line source slices.

---

## Zero-Setup Runtime & Packaging

- **Native Installers:** Windows NSIS (`.exe`, per-user, embedded WebView2 bootstrapper) & MSI (`.msi`), macOS Apple Silicon & Intel (`.dmg`), and Linux (`.AppImage` & `.deb`).
- **Bundled `packwiz` Sidecar:** Provisioned via `scripts/fetch-sidecars.mjs` and bundled with Tauri `externalBin`.
- **On-Demand Provisioning:**
  - **Eclipse Temurin JREs (8 / 17 / 21):** Auto-selected by Minecraft version and SHA-256 verified against Adoptium.
  - **Headless Test Runners & Audit Mods:** Cached in `<cache_dir>/modpack-studio/` and hardlinked into isolated runners without polluting your pack's `mods/`.

---

## CLI Reference

Install the standalone `modpack` binary from GitHub Releases (or build with `cargo build --release -p modpack-cli`):

```bash
# Workspace & Mod Management
modpack -C <dir> init --name "My Pack" --mc 1.21.1 --loader neoforge
modpack -C <dir> adopt --name "My Pack" --mc 1.21.1 --loader neoforge
modpack -C <dir> search "create" --mc 1.21.1 --loader neoforge
modpack -C <dir> add sodium --side client [--pin 0.6.0] [--platform curseforge]
modpack -C <dir> remove sodium
modpack -C <dir> toggle sodium --enable=false
modpack -C <dir> update [--dry-run]
modpack -C <dir> sync
modpack -C <dir> prune
modpack -C <dir> doctor

# Config Scopes & Keybinds
modpack -C <dir> config sync-scopes [--promote --save <world> --file <name.toml>]
modpack -C <dir> config audit-keybinds

# 6-Lens Tweaking Workbench
modpack -C <dir> tweak scan
modpack -C <dir> tweak unify tin --canonical-mod mekanism --mode kubejs
modpack -C <dir> tweak worldgen
modpack -C <dir> tweak loot minecraft:diamond
modpack -C <dir> tweak rpg

# Export & Pre-Publish Compliance
modpack -C <dir> export -o pack.mrpack --format mrpack --side both --check-compliance
modpack -C <dir> export -o pack.zip --format curseforge --side both
modpack -C <dir> export -o server-pack/ --format server

# FTB Quests Localization & Localhost RCON
modpack -C <dir> quests extract-i18n [--dry-run]
modpack -C <dir> rcon reload [--port 25575] [--password <pw>]
modpack -C <dir> rcon send "tps"

# Automated Testing, Bisection & Forensics
modpack -C <dir> test lint|scripts|stress|parity|all [--mspt-threshold 50]
modpack -C <dir> bisect --oracle crash|regex|mspt|id
modpack -C <dir> forensics parse [path/to/crash.txt]
modpack -C <dir> forensics ai-bundle [path/to/crash.txt] --max-tokens 6000

# Snapshots, Rollback & MCP Server
modpack -C <dir> snapshot create "before-tweaks"
modpack -C <dir> snapshot list
modpack -C <dir> rollback <snapshot-id>
modpack -C <dir> mcp
```

---

## MCP Server (AI Agent Integration)

Connect Modpack Studio to AI coding assistants over stdio JSON-RPC 2.0:

```json
{
  "mcpServers": {
    "modpack-studio": {
      "command": "modpack",
      "args": ["-C", "/path/to/your/modpack", "mcp"]
    }
  }
}
```

### Exposed MCP Tools (12)

| Tool | Description |
| :--- | :--- |
| `pack_inspect` | Read `pack.toml`, `index.toml`, hard-dependency DAG, active mods, and diagnostics. |
| `mod_manage` | Search Modrinth/CurseForge (deduplicated), add/remove/pin/toggle/side mods, and update. |
| `config_patch` | List/read/patch typed config keys, sync `serverconfig` scopes, or audit keybinds. |
| `publish_lint` | Run Pre-Publish License & Modrinth Compliance Linter before exporting. |
| `tweaker_run` | Scan all 6 Tweaking Workbench lenses or write non-destructive KubeJS/datapack patches. |
| `bisect_crash` | Run headless smoke tests or DAG-aware automated crash bisection. |
| `snapshot_rollback` | List or restore pre-edit snapshots. |
| `diagnostics_run` | Run Diagnostic Suites (`lint`, `scripts`, `stress`, `parity`, `all`). |
| `forensics_parse_log` | Tier 1 deterministic crash/log culprit attribution. |
| `forensics_analyze_deep` | Tier 2 deep correlated timeline, Mixin collision matrix, and sliced code context. |
| `rcon_command` | Send `/reload` or console commands strictly to a local `127.0.0.1` server over RCON. |
| `quests_extract_i18n` | Preview or extract hardcoded FTB Quests `.snbt` strings into `en_us.json` / `en_us.snbt`. |

---

## Project Structure

```text
modpackmaker/
├── core/                   # Shared Rust core library (`modpack-core`)
│   └── src/
│       ├── manifest.rs     # packwiz:1.1.0 pack.toml, index.toml, *.pw.toml, .studio/metadata.json
│       ├── cache_db.rs     # SQLite dual-hash (sha1 + sha256) cache, jar_index & mod_packages tables
│       ├── jar_index.rs    # Base Minecraft + mod JAR indexer & McDataLayout (1.20 vs 1.21+)
│       ├── tweaker.rs      # 6-lens Tweaking Workbench scanner & non-destructive patch generators
│       ├── patch_writer.rs # Managed datapack & KubeJS diff previewer with snapshot-before-mutate
│       ├── curseforge.rs   # CurseForge API client, packwiz zero-key search & cross-platform dedup
│       ├── modrinth.rs     # Modrinth API client
│       ├── sync.rs         # Mod install, sync, hardlink cache, worldgen removal guard, side/pin
│       ├── adopt.rs        # Non-destructive SHA-1 + SHA-256 instance adoption
│       ├── export.rs       # Compliance linter, .mrpack, CurseForge .zip, server packs, modlist/changelog
│       ├── config_editor.rs# Comment-preserving config editor, scope sync & keybind conflict auditor
│       ├── external_apps.rs# Cross-platform editor, launcher, Git/terminal & URL launcher
│       ├── ftb_quests_i18n.rs # FTB Quests .snbt i18n extractor & translation coverage matrix
│       ├── rcon.rs         # Localhost-only (127.0.0.1) Source RCON client
│       ├── diagnostics_suite.rs # Diagnostic Suites A–E, MCreator detector & Spark + GC stress suite
│       ├── bisect.rs       # ModDependencyDag + 4 Symptom Oracle binary search engine
│       ├── forensics.rs    # Tier 1 deterministic & Tier 2 AI-bundled log/crash forensics
│       ├── server_runner.rs# Mojang Piston, Fabric/NeoForge/Forge/Quilt & isolated runner provisioner
│       ├── java.rs         # Auto-detection & SHA-256 verified Temurin JRE 8/17/21 provisioner
│       ├── snapshot.rs     # Atomic pre-edit `.studio/snapshots/` & side-by-side diff/rollback
│       └── mcp.rs          # JSON-RPC 2.0 stdio MCP server (12 tools)
├── cli/                    # Standalone `modpack` CLI binary (`modpack-cli`)
├── src-tauri/              # Tauri v2 desktop shell, sidecars, capabilities & installer config
├── scripts/                # Build helper scripts (`fetch-sidecars.mjs`)
└── src/                    # React 19 + TypeScript + Tailwind v4 + Zustand desktop UI
    ├── pages/              # Welcome, Mods, Configs, Tweaker, Testing, Backups, Export
    └── components/         # ConfigEditor, ConfigScopeBanner, SparkProfileView, QuestI18nPanel,
                            # Tier1CrashForensicsCard, TestingAutomationPanel, SettingsModal, etc.
```

---

## Building Locally & Creating Installers

### Prerequisites

- **Node.js 20+** and `npm`
- **Rust (stable)** with `cargo` and `clippy`
- **Go 1.23+** (optional; only needed if `packwiz` release download falls back to source build)
- **Linux only:** `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`

### Run in Development

```bash
npm install
npm run fetch-sidecars
npm run tauri dev
```

### Build Native Installers & Release CLI

```bash
# Provision bundled packwiz sidecar (use --strict to fail if unavailable)
node scripts/fetch-sidecars.mjs --strict

# Build desktop installers for the current OS:
#   Windows -> src-tauri/target/release/bundle/nsis/*.exe & msi/*.msi
#   macOS   -> src-tauri/target/release/bundle/dmg/*.dmg
#   Linux   -> src-tauri/target/release/bundle/appimage/*.AppImage & deb/*.deb
npm run tauri build

# Build standalone `modpack` CLI binary:
cargo build --release -p modpack-cli
```

### Verification Commands

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
npm run build
```

---

## Publishing a Public Release

Modpack Studio includes automated GitHub Actions workflows in [`.github/workflows/ci.yml`](.github/workflows/ci.yml) and [`.github/workflows/release.yml`](.github/workflows/release.yml).

To publish a release:

1. Ensure `version` matches across `Cargo.toml`, `package.json`, and `src-tauri/tauri.conf.json`, and update `CHANGELOG.md`.
2. Merge your release branch into `main`.
3. Tag and push:
   ```bash
   git tag v1.0.0
   git push origin main --tags
   ```
4. GitHub Actions automatically runs tests & clippy, builds Windows (`.exe` NSIS + `.msi`), macOS (Apple Silicon & Intel `.dmg`), Linux (`.AppImage` + `.deb`), and standalone `modpack` CLI archives, and attaches them to a draft GitHub Release ready to publish.

---

## Credits & License

Modpack Studio builds on open-source tools from the Minecraft modding and developer ecosystems: **packwiz** (MIT), **Eclipse Adoptium / Temurin** (GPL-2.0 w/ CPE), **Modrinth & CurseForge**, **Fabric / NeoForge / Forge / Quilt**, **KubeJS** (LGPL-3.0), **Spark** (MIT), **Tauri v2** (MIT / Apache-2.0), **SQLite / rusqlite**, and **React / Zustand / Tailwind CSS / Lucide**.

Licensed under the [MIT License](LICENSE).

*Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.*
