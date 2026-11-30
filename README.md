# Modpack Studio

A native Windows desktop **Modpack IDE & CLI** for Minecraft modpack creators. Built with Rust, Tauri v2, React, TypeScript, and CodeMirror 6.

Works directly inside your existing launcher directories (Prism, MultiMC, Modrinth App, CurseForge, ATLauncher, FTB, GDLauncher, `.minecraft`) without replacing your launcher.

## Features

- **Dual Interface:**
  - **Easy Mode** — Clean studio console for installing mods/shaders/resource packs/datapacks, editing configs, managing backups, and exporting packs.
  - **Advanced IDE** — Lightweight Minecraft-focused code editor with Pack Explorer, Search in Files (`Ctrl+Shift+F`), CodeMirror 6 (JS/JSON/TOML/Properties + KubeJS snippets), Command Palette (`Ctrl+K`), right-click context menus, Dependency Graph, Git integration, and Problems/Logs/Terminal drawer (`Ctrl+\``).
- **3 Studio Finishes:** Graphite & Copper (default), Studio Paper (light), and Forest Ink.
- **Dedicated Modpack Editors (Easy Builder + Advanced Code):**
  - **Scripting & Recipes:** KubeJS, Custom Machinery / Scripts
  - **UI & Menus:** FancyMenu, Drippy Loading Screen, Item Obliterator, Controlling
  - **FTB Suite:** FTB Quests, FTB Chunks, FTB Ranks, FTB Teams & Essentials
  - **Odyssey Suite:** Heracles, Argonauts, Cadmus, Prometheus
  - **Guides & Stages:** Patchouli & Game Stages
- **Deterministic Manifests & Global Jar Cache:** `pack.toml` + `pack.lock` with SHA-1 adoption, content-addressed `.jar` cache (SQLite indexed), pre-edit snapshots, and diff/rollback.
- **Crash & Compatibility Tools:** Headless server smoke test, automated binary-search crash bisect, MC/loader migration checker, and log/crash culprit diagnostics.
- **Import & Export:** `.mrpack`, CurseForge `.zip`, standalone Server Packs, `MODLIST.md`, and `CHANGELOG.md`.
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
cargo clippy --workspace --all-targets
```
