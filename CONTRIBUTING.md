# Contributing to Modpack Studio

Thank you for contributing to Modpack Studio!

## Development Setup

1. Install **Node.js 20+** and **Rust (stable)** with `clippy`.
2. Install dependencies and fetch the bundled `packwiz` sidecar:
   ```bash
   npm install
   npm run fetch-sidecars
   ```
3. Launch the desktop app in development mode:
   ```bash
   npm run tauri dev
   ```

## Architecture & Invariants

- **Rust Core (`core/src/`):** All business logic lives in `modpack-core` and is shared across the Tauri desktop app (`src-tauri/`), standalone CLI (`cli/`), and MCP server (`core/src/mcp.rs`).
- **Snapshot-Before-Mutate:** Any automated file write to a user workspace must call `snapshot::create_snapshot` first (unless `skip_snapshot: true` is explicitly passed).
- **Version-Aware Minecraft Data Paths:** Always use `McDataLayout` in `core/src/jar_index.rs` instead of hardcoding `recipe` vs `recipes`, `loot_table` vs `loot_tables`, or `c:` vs `forge:`.
- **Isolated Audit & Profiling Runners:** Never copy profiling/audit mods (such as Spark) into the user's `mods/`; stage them in the isolated headless runner cache.
- **Localhost RCON Only:** RCON connections must bind strictly to `127.0.0.1`.

## Required Checks Before Opening a PR

All three verification commands must pass with zero failures and zero warnings:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
npm run build
```
