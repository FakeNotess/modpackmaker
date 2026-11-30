# Modpack Studio

A native Windows desktop **Modpack IDE & CLI** for Minecraft modpack creators. Built with Rust, Tauri v2, React 19, TypeScript, and CodeMirror 6.

Works directly inside your existing launcher directories (Prism, MultiMC, Modrinth App, CurseForge, ATLauncher, FTB, GDLauncher, `.minecraft`) without replacing your launcher.

## Features

- **Dual Interface:**
  - **Easy Mode** — Clean studio console with Installed Content (Installed Mods + Add Content), Modpack Editors (with built-in Config Editor), Balance & Damage Workbench, Backups, Export & Tools, and per-pack Settings.
  - **Advanced IDE** — Lightweight Minecraft-focused code editor with Pack Explorer, Search in Files (`Ctrl+Shift+F`), CodeMirror 6 (JS/JSON/TOML/Properties + KubeJS snippets), Command Palette (`Ctrl+K`), right-click context menus, Dependency Graph, Git integration, and Problems/Logs/Terminal drawer (`Ctrl+\``).
- **3 Studio Finishes:** Graphite & Copper (default), Studio Paper (light), and Forest Ink.
- **Dedicated Modpack Editors (Easy Builder + Advanced Code):**
  - **Config Editor:** Auto-typed visual TOML/JSON/JSON5/properties editor
  - **Scripting & Recipes:** KubeJS, Custom Machinery / Scripts
  - **UI & Menus:** FancyMenu, Drippy Loading Screen, Item Obliterator, Controlling
  - **FTB Suite:** FTB Quests, FTB Chunks, FTB Ranks, FTB Teams & Essentials
  - **Odyssey Suite:** Heracles, Argonauts, Cadmus, Prometheus
  - **Guides & Stages:** Patchouli & Game Stages
- **Balance & Damage Workbench:**
  - Scans weapons & armor across installed JARs, datapacks, and optional KubeJS runtime dumps (`/modpackstudio_dump_gear`), flagging OP outliers against vanilla Netherite baselines with 1-click KubeJS balance patches.
  - Identifies all registered `damage_type` definitions, highlights overlapping elemental families (e.g. multiple `dark`/`void`/`lightning` types across mods), and generates unified `#modpack_studio:is_<family>` tag JSON + KubeJS hooks.
- **Version & Loader Migration Assistant:**
  - Checks mod compatibility for target MC versions/loaders and automatically transfers compatible Modrinth mods, configs, scripts, datapacks, and overrides into a brand-new instance with `MIGRATION_REPORT.md`.
- **Java Runtime Manager:**
  - Auto-detects local Java installations in **Settings → Java Runtimes** and downloads official Eclipse Temurin JDKs (Java 8, 17, 21) directly into Modpack Studio's managed runtimes folder.
- **Deterministic Manifests & Global Jar Cache:** `pack.toml` + `pack.lock` with SHA-1 adoption, SQLite-indexed `.jar` cache, pre-edit snapshots, and diff/rollback.
- **Crash & Export Tools:** Headless server smoke test, automated binary-search crash bisect, `.mrpack`, CurseForge `.zip`, standalone Server Packs, `MODLIST.md`, and `CHANGELOG.md`.
- **CLI & MCP Server:** Full `modpack` CLI (`init`, `adopt`, `search`, `add`, `remove`, `update`, `toggle`, `sync`, `export`, `test`, `bisect`, `prune`, `snapshot`, `rollback`, `doctor`, `mcp`).

## Development

Prerequisites: Node.js 20+, Rust 1.85+ (MSVC toolchain on Windows).

```powershell
# Install frontend dependencies
npm install

# Run desktop app in dev mode
npm run tauri dev

# Build production Windows installers (.msi / .exe)
npm run tauri build
```

## Verification

```powershell
# Frontend typecheck & production bundle
npm run build

# Rust tests & lints
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
