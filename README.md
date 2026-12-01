AI notice: the UI of the program is quite vibecoded, and these docs are AI-generated for the time being.

# Modpack Studio

A native, zero-setup desktop **Modpack IDE, CLI, and MCP Server** for Minecraft modpack creators. Built with **Rust**, **Tauri v2**, **React 19**, **TypeScript**, **Zustand**, and **CodeMirror 6**.

Works directly inside your existing launcher instances (**Prism Launcher**, **MultiMC**, **Modrinth App**, **CurseForge**, **ATLauncher**, **FTB App**, **GDLauncher**, and `.minecraft`) without replacing your launcher, while standardizing on **`packwiz:1.1.0`** manifests so every pack remains Git-friendly and portable.

---

## Table of Contents

- [Core Features](#core-features)
- [Dual-Mode Interface & Shortcuts](#dual-mode-interface--shortcuts)
- [Zero-Setup Runtime & Packaging](#zero-setup-runtime--packaging)
- [Manifest Format & Cache Architecture](#manifest-format--cache-architecture)
- [Modpack Editors & Schema Inspector](#modpack-editors--schema-inspector)
- [Balance & Damage Workbench](#balance--damage-workbench)
- [Automated Diagnostics & Two-Tier Crash Forensics](#automated-diagnostics--two-tier-crash-forensics)
- [CLI Reference](#cli-reference)
- [MCP Server (AI Agent Integration)](#mcp-server-ai-agent-integration)
- [Project Structure](#project-structure)
- [Development & Building Installers](#development--building-installers)
- [Credits & Licenses](#credits--licenses)

---

## Core Features

- **Dual-Mode UI with State Continuity:** Switch seamlessly between **Easy Mode** (card-based studio) and **Advanced IDE** (VS Code-style workbench) without losing open tabs, unsaved CodeMirror buffers, or running logs.
- **3 Studio Finishes & Adaptive Density:** `Graphite & Copper` (default dark), `Studio Paper` (light), and `Forest Ink` (deep slate-green), automatically adapting spacing and radii between Studio and IDE density.
- **Cross-Platform Mod Management (Modrinth + CurseForge):**
  - Unified search, version pinning, client/server side tagging, and orphan library pruning.
  - **Cross-Platform Fallback:** Installing a mod unavailable on Modrinth automatically falls back to CurseForge and places the `.jar` directly into `mods/` (and bundles it into `overrides/mods/` on `.mrpack` export).
  - **Zero-Key CurseForge Support:** Uses the bundled `packwiz` sidecar when no CurseForge API key is configured. If a mod author disables third-party downloads, Modpack Studio automatically opens the **CurseForge Desktop App** directly to that mod (`curseforge://install?addonId=...`).
- **Standardized `packwiz:1.1.0` Manifests:** Generates `pack.toml`, SHA-256 `index.toml`, and `mods/*.pw.toml` (`resourcepacks/*.pw.toml`, `shaderpacks/*.pw.toml`) with zero schema drift against external `packwiz` CLI and Prism Launcher. App-specific metadata lives cleanly in `.studio/metadata.json`.
- **Automatic Pre-Edit Snapshots & Rollback:** Every mod change, config edit, balance patch, or MCP write creates an atomic snapshot under `.studio/snapshots/` with side-by-side file diffs and 1-click rollback.
- **Version & Loader Migration Assistant:** Audits mod availability for a target Minecraft version and loader, migrating compatible mods, configs, KubeJS scripts, and datapacks into a fresh workspace with `MIGRATION_REPORT.md`.

---

## Dual-Mode Interface & Shortcuts

### Easy Mode Tabs
| Tab | Purpose |
| :--- | :--- |
| **Installed Content** | Manage installed mods (enable/disable, side, pin, tags, notes) + unified Add Content browser (Modrinth & CurseForge cross-platform install). |
| **Modpack Editors** | Visual Config Editor, KubeJS & Custom Machinery Builder, Item Obliterator, Game Stages, and Unified CodeMirror 6 Schema Inspector. |
| **Balance & Damage** | 1-click Headless Stat Dump, OP Weapon/Armor Outlier Audit (Z-score & Netherite baselines), and Damage Type Unifier. |
| **Testing & Crashes** | Level 1 Crash & Log Forensics GUI (drag-and-drop or workspace crash reports), 1-click Smoke Test, DAG Auto-Bisect, and Diagnostic Suites A–E. |
| **Backups** | Pre-edit snapshots, side-by-side mod/config diff viewer, and 1-click rollback. |
| **Export & Tools** | Side-aware `.mrpack`, CurseForge `.zip`, standalone Server Pack export, `MODLIST.md` / `CHANGELOG.md` generators, and Migration Assistant. |
| **Pack Settings** | Pack metadata (`pack.toml`), version/loader settings, and `index.toml` sync. |

### Advanced IDE Mode
- **Activity Bar:** Pack Explorer, Search in Files, Search Mods, Installed Mods, Interactive Dependency Graph (React Flow), Git Version Control (system `git` + built-in `libgit2` fallback), Snapshots, and Export/Tools.
- **Optional Contextual Drawer (`Settings → IDE Contextual Drawer`):** Opens a two-way synced visual form/rule drawer (`150ms` debounced) beside CodeMirror 6 when editing TOML/JSON/JSON5/Properties configs, `item_obliterator.json5`, or KubeJS server scripts. Toggle per-session with `[Split Form]`.
- **Bottom Workbench Drawer:** `Problems`, `Log / Crash Viewer` (with pinned Tier 1 Culprit Banner and drag-and-drop log import), and `Terminal`.

### Global Keyboard Shortcuts
| Shortcut | Action |
| :--- | :--- |
| `Ctrl+K` / `Ctrl+Shift+P` | Open Command Palette |
| `Ctrl+P` | Quick Open (auto-switches to IDE mode) |
| `Ctrl+Shift+F` | Global Search in Files (auto-switches to IDE mode) |
| ``Ctrl+` `` | Toggle Bottom Workbench Drawer (auto-switches to IDE mode) |
| `Ctrl+B` | Toggle Primary Sidebar (IDE mode) |
| `Ctrl+S` | Save Active File |
| `Ctrl+,` | Open App Settings (General, Studio Finish, Java Runtimes, Storage & Cleanup, Credits) |
| `Ctrl+/` | Keyboard Shortcuts Reference |

---

## Zero-Setup Runtime & Packaging

Modpack Studio ships as a self-contained native installer (Windows NSIS `currentUser` with embedded WebView2 bootstrapper — no UAC prompt; macOS `.dmg`; Linux `.AppImage` / `.deb`).

- **Bundled Sidecars & Resources:**
  - `packwiz` CLI bundled via Tauri `externalBin` (`src-tauri/binaries/packwiz-<target-triple>`), provisioned automatically by `scripts/fetch-sidecars.mjs`.
  - Offline KubeJS audit dump script & manifest templates bundled under `src-tauri/resources/templates/`.
  - Static `git2` (`libgit2`) fallback compiled directly into the Rust core so Git init/status/commit work even when Git is not installed on the system.
- **Silent On-Demand Provisioning (with live header progress pill):**
  - **Eclipse Temurin JREs (8 / 17 / 21):** Auto-selected by Minecraft version (`<1.17` → Java 8, `1.17–1.20.4` → Java 17, `>=1.20.5` → Java 21), SHA-256 verified against the Adoptium API, and extracted into `<app_data_dir>/runtimes/temurin-{major}/`.
  - **Vanilla Server JARs & Loaders:** Resolved from Mojang Piston `version_manifest_v2.json` (SHA-1 verified) and official Fabric / NeoForge / Forge / Quilt server APIs into isolated runners with auto-generated `eula.txt` and fast flat-world `server.properties` (`max-tick-time=-1`).
  - **Audit Runner Mods:** `kubejs` and required dependencies (`rhino`, `architectury-api`) cached in `<app_data_dir>/cache/audit-mods/` and hardlinked into isolated headless runners without modifying your pack's `mods/`.

---

## Manifest Format & Cache Architecture

- **Root Pack Files (`packwiz:1.1.0`):**
  - `pack.toml` — Pack metadata, `[index]` SHA-256 hash reference, and `[versions]` (`minecraft` + `fabric`/`neoforge`/`forge`/`quilt`).
  - `index.toml` — SHA-256 index of all `mods/*.pw.toml`, `resourcepacks/*.pw.toml`, and `shaderpacks/*.pw.toml` metafiles.
  - `mods/<slug>.pw.toml` — Standard `packwiz` mod metadata with download hash and Modrinth/CurseForge update blocks.
- **Sidecar Directory (`.studio/`):**
  - `.studio/metadata.json` — Tags, notes, version pins, enabled state, dependency graph links, and audit overrides.
  - `.studio/snapshots/` — Pre-edit workspace snapshots.
  - `.studio/dumps/` — Headless gear stat & damage type JSON dumps.
- **Global SQLite Cache (`cache_index.sqlite`):**
  - `artifacts` table dual-indexed by `sha1` (Modrinth/CurseForge adoption) and `sha256` (`packwiz` verification), using OS hardlinks with copy fallback across drives.
  - `mod_packages` table mapping Java package prefixes (`com.author.mod`) to `.pw.toml` mods for `< 5ms` stack-frame crash attribution.

---

## Modpack Editors & Schema Inspector

- **Unified Structured Code & Schema Inspector (CodeMirror 6):**
  - Handles FTB Quests/Chunks/Ranks/Teams (`.snbt`), Heracles/Argonauts/Cadmus/Prometheus/Patchouli (`.json`/`.json5`), FancyMenu & Drippy Loading Screen layouts (`.txt`), KubeJS (`.js`), and TOML/Properties files.
  - Live syntax & schema diagnostics (SNBT bracket/quote checks, JSON5 validation, FancyMenu block & asset path checks) plus **In-Game Editor** tips and **Open External** actions.
- **High-ROI Visual Builders:**
  - **Visual Config Editor:** Auto-typed controls for TOML, JSON, JSON5, `.properties`, and `options.txt` with inline `#`/`//` comment tooltips, parsed `Range` min/max & `Allowed Values` enum constraints, comment/order-preserving saves, and two-way CodeMirror raw view.
  - **KubeJS & Custom Machinery Builder:** Shaped/shapeless/smelting/remove recipes, `ServerEvents.tags` injectors, and Custom Machinery machine JSON schemas.
  - **Item Obliterator Builder:** Visual item, `#tag`, and `!modid:*` ban list editor (`config/item_obliterator.json5`).
  - **Game Stages Builder:** Visual item, recipe, and dimension stage gates (`kubejs/server_scripts/game_stages.js`).

---

## Balance & Damage Workbench

- **1-Click Automatic Headless Stat Dump:** Injects `kubejs/server_scripts/__studio_audit_dump.js` into an isolated runner, exports registered weapon/armor stats (`Attack Damage`, `Attack Speed`, `Armor`, `Toughness`, `Knockback Resistance`, `Durability`) to `.studio/dumps/gear_stats.json` and `DamageType` registries to `.studio/dumps/damage_types.json`, and stops cleanly via `server.stop()`.
- **OP Outlier Audit:** Compares every weapon and armor piece against vanilla Netherite baselines with Z-scores and percentage deltas, generating non-destructive KubeJS `ItemEvents.modification` patches in `kubejs/server_scripts/balance_gear_overrides.js`.
- **Damage Type Unifier:** Clusters overlapping elemental damage types (`void`, `dark`, `lightning`, `holy`, `fire`, `ice`, `poison`, `magic`) across mods and generates unified `kubejs/data/c/tags/damage_type/<element>.json` tags and optional `EntityEvents.hurt` normalization hooks.

---

## Automated Diagnostics & Two-Tier Crash Forensics

### Automated Diagnostic Suites (A–E)
- **Suite A (`lint`):** Sub-second static pre-flight linter — duplicate mod IDs, missing hard dependencies, client-only mod leak detector (`environment: "client"`, `clientSideOnly = true`, client-only mixins), JSON/JSON5/TOML/SNBT syntax validation, and `pack.mcmeta` `pack_format` verification.
- **Suite B (`scripts`):** KubeJS startup/server/client log scraper, duplicate crafting/smelting recipe collision detector across JARs/datapacks/KubeJS, and loot table JSON validator.
- **Suite C (`stress`):** Headless tick-lag / MSPT analysis (avg & p95 MSPT against configurable threshold, default `50.0ms`).
- **Suite D (`bisect`):** DAG-aware binary search (`ModDependencyDag` parsed from `fabric.mod.json` / `mods.toml` / `neoforge.mods.toml`) supporting 4 **Symptom Oracles**: `crash`, `regex` (custom log pattern), `mspt` (lag threshold), and `id` (missing item/recipe regression).
- **Suite E (`parity`):** Client vs. server side parity and KubeJS script sync checks.

### Two-Tier Log & Crash Forensics
- **Tier 1 (Deterministic Engine — GUI + CLI + MCP):** Pure Rust zero-AI analyzer mapping Mixin conflicts (`MixinApplyError` / `MixinTransformerError`), Watchdog tick hangs, OOM/native `hs_err`, missing dependencies, class mismatches, and KubeJS/JSON/SNBT errors to exact `.pw.toml` mods, stack frames, and file lines with 1-click Disable Mod / Open File actions.
- **Tier 2 (Deep AI Forensics — Headless CLI & MCP Only, No GUI):** Correlated multi-log deduplicated timeline, Mixin collision matrix across installed JARs, suspect `.pw.toml` manifests, ±30-line implicated file slices, ready-to-invoke MCP actions, and token-budget truncation preserving the root exception and Mixin collision matrix.

---

## CLI Reference

Run via `modpack` (or `cargo run -p modpack-cli --`):

```bash
# Workspace & Pack Management
modpack -C <dir> init --name "My Pack" --mc 1.21.1 --loader fabric
modpack -C <dir> adopt --name "My Pack" --mc 1.21.1 --loader fabric
modpack -C <dir> search "create" --mc 1.21.1 --loader neoforge
modpack -C <dir> add sodium --side client [--pin 0.6.0] [--platform curseforge]
modpack -C <dir> remove sodium
modpack -C <dir> toggle sodium --enable=false
modpack -C <dir> update [--dry-run]
modpack -C <dir> sync
modpack -C <dir> prune
modpack -C <dir> doctor

# Export
modpack -C <dir> export -o pack.mrpack --format mrpack --side both
modpack -C <dir> export -o pack.zip --format curseforge --side both
modpack -C <dir> export -o server-pack/ --format server

# Snapshots & Rollback
modpack -C <dir> snapshot create "before-balance"
modpack -C <dir> snapshot list
modpack -C <dir> rollback <snapshot-id>

# Automated Diagnostics & Symptom Bisection
modpack -C <dir> test lint
modpack -C <dir> test scripts
modpack -C <dir> test stress --mspt-threshold 50
modpack -C <dir> test parity
modpack -C <dir> test all
modpack -C <dir> bisect --oracle crash
modpack -C <dir> bisect --oracle regex --pattern "Exception ticking world"
modpack -C <dir> bisect --oracle mspt --max-mspt 45

# Two-Tier Log & Crash Forensics
modpack -C <dir> forensics parse [path/to/crash.txt]
modpack -C <dir> forensics ai-bundle [path/to/crash.txt] --max-tokens 6000

# Model Context Protocol (MCP) Stdio Server
modpack -C <dir> mcp
```

---

## MCP Server (AI Agent Integration)

Expose Modpack Studio to AI coding agents (Claude Desktop, Cursor, Antigravity, etc.) over stdio JSON-RPC 2.0:

```json
{
  "mcpServers": {
    "modpack-studio": {
      "command": "modpack",
      "args": ["-C", "C:/path/to/your/modpack", "mcp"]
    }
  }
}
```

### Exposed MCP Tools
| Tool | Description |
| :--- | :--- |
| `pack_inspect` | Read `pack.toml`, `index.toml`, hard-dependency DAG, active mods, and diagnostics. |
| `mod_manage` | Search Modrinth/CurseForge, add/remove/pin/toggle/side mods, and run `packwiz`-compatible updates. |
| `config_patch` | List, read, or patch typed keys in TOML/JSON/JSON5/Properties files with automatic pre-edit snapshots. |
| `audit_run` | Run balance audit scan (or headless stat dump when `headless: true`) returning OP outliers & damage overlaps. |
| `bisect_crash` | Run headless smoke test (`mode: "smoke"`) or DAG-aware crash bisection (`mode: "bisect"`). |
| `snapshot_rollback` | List or restore pre-edit snapshots. |
| `diagnostics_run` | Run Diagnostic Suites (`lint`, `scripts`, `stress`, `parity`, `all`) with structured issue attribution. |
| `forensics_parse_log` | Tier 1 deterministic crash/log culprit attribution. |
| `forensics_analyze_deep` | Tier 2 deep correlated timeline, Mixin collision matrix, `.pw.toml` manifests, and ±30-line code slices. |

---

## Project Structure

```text
modpackmaker/
├── core/                   # Shared Rust core library (`modpack-core`)
│   └── src/
│       ├── manifest.rs     # packwiz:1.1.0 pack.toml, index.toml, *.pw.toml, .studio/metadata.json
│       ├── cache_db.rs     # SQLite dual-hash (sha1 + sha256) cache & mod_packages reverse index
│       ├── sync.rs         # Modrinth/CurseForge install, sync, hardlink cache, side/pin management
│       ├── adopt.rs        # Non-destructive SHA-1 + SHA-256 instance adoption
│       ├── export.rs       # .mrpack (with cross-platform overrides), CurseForge .zip, server packs
│       ├── config_editor.rs# Comment/order-preserving TOML/JSON5/Properties parser & constraint extractor
│       ├── balance.rs      # Headless stat dump, Z-score OP outlier audit, Damage Type Unifier
│       ├── bisect.rs       # ModDependencyDag + Symptom Oracle binary search engine
│       ├── diagnostics_suite.rs # Automated Diagnostic Suites A-E (lint, scripts, stress, parity)
│       ├── forensics.rs    # Tier 1 deterministic & Tier 2 AI-bundled log/crash forensics
│       ├── server_runner.rs# Mojang Piston, Fabric/NeoForge/Forge/Quilt, and audit-mod provisioners
│       ├── java.rs         # Auto-detection & SHA-256 verified Temurin JRE 8/17/21 provisioner
│       ├── git.rs          # System Git with static libgit2 (`git2`) fallback
│       ├── snapshot.rs     # Atomic pre-edit `.studio/snapshots/` & side-by-side diff/rollback
│       └── mcp.rs          # JSON-RPC 2.0 stdio MCP server (9 tools)
├── cli/                    # Standalone `modpack` CLI binary (`modpack-cli`)
├── src-tauri/              # Tauri v2 desktop shell, sidecars, capabilities, installer config
│   ├── binaries/           # Bundled `packwiz-<target-triple>` sidecars (via `scripts/fetch-sidecars.mjs`)
│   └── resources/          # Bundled offline KubeJS dump script & pack.toml templates
├── scripts/                # Build helper scripts (`fetch-sidecars.mjs`)
└── src/                    # React 19 + TypeScript + Tailwind v4 + CodeMirror 6 + Zustand UI
    ├── store/              # Persisted UI preferences (`useUiPreferencesStore.ts`)
    └── components/         # ModpackEditors, ConfigEditor, ContextualDrawer, BalanceWorkbench,
                            # Tier1CrashForensicsCard, TestingAutomationPanel, BottomPanel, SettingsModal
```

---

## Development & Building Installers

### Prerequisites
- **Node.js 20+**
- **Rust 1.85+** (MSVC toolchain on Windows)
- **Go 1.22+** (optional — used by `npm run fetch-sidecars` to build the bundled `packwiz` sidecar binary if no prebuilt release asset is found)

### Commands

```powershell
# 1. Install frontend dependencies
npm install

# 2. Provision bundled `packwiz` sidecar binary for your platform
npm run fetch-sidecars

# 3. Launch desktop app in dev mode
npm run tauri dev

# 4. Build single-click production installer (.exe NSIS / .dmg / .AppImage / .deb)
npm run tauri build
```

### Verification

```powershell
# Frontend typecheck & production bundle
npm run build

# Rust tests & strict lints
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

---

## Credits & Licenses

Modpack Studio builds on open-source tools and ecosystem standards:
- **[packwiz](https://github.com/packwiz/packwiz)** (MIT) — Modpack manifest format & bundled CLI sidecar
- **[Eclipse Adoptium (Temurin)](https://adoptium.net/)** (GPL-2.0 w/ CPE) — Managed Java 8/17/21 JRE runtimes
- **[Modrinth](https://modrinth.com/)** & **[CurseForge](https://www.curseforge.com/)** — Mod/asset APIs
- **[Fabric](https://fabricmc.net/)**, **[NeoForge](https://neoforged.net/)**, **[Forge](https://minecraftforge.net/)**, & **[Quilt](https://quiltmc.org/)** — Mod loaders & server metadata APIs
- **[KubeJS](https://kubejs.com/)** (LGPL-3.0) — Server scripting, balance overrides, and headless stat dump harness
- **[Tauri v2](https://tauri.app/)** (MIT / Apache-2.0), **[CodeMirror 6](https://codemirror.net/)** (MIT), **[React Flow](https://reactflow.dev/)** (MIT), **[SQLite](https://www.sqlite.org/)**, **[libgit2](https://libgit2.org/)**, **React**, **Zustand**, **Tailwind CSS**, and **Lucide Icons**

*Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.*
