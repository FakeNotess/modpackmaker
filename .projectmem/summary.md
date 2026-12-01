# projectmem - modpackmaker

_Last updated: 2026-12-01_

## Project purpose
A native Windows desktop **Modpack IDE & CLI** for Minecraft modpack creators. Built with Rust, Tauri v2, React, TypeScript, and CodeMirror 6.

## Recent issues
- No issues logged yet.

## Decisions
- Standardized on packwiz:1.1.0 manifests (pack.toml, index.toml, *.pw.toml) with .studio/metadata.json sidecar, dual-hash sha1+sha256 SQLite cache, CodeMirror 6 Schema Inspector replacing 11 bespoke mod GUIs, DAG-aware auto-bisect, and 6-tool MCP server. [core/src/manifest.rs]
- Configured zero-setup single-click Tauri packaging: bundled packwiz sidecar + templates, static libgit2 Git fallback, SHA-256 verified Adoptium JRE provisioner, Mojang Piston vanilla server & audit-mod cache, NSIS currentUser + embedBootstrapper, and background bootstrap_environment with... [src-tauri/tauri.conf.json]
- Added SQLite mod_packages reverse index, Diagnostic Suites A-E (lint, scripts/recipes, stress/MSPT, symptom-oracle bisect, parity), Tier 1 deterministic forensics (GUI/CLI/MCP), and Tier 2 AI forensics bundle (CLI/MCP only, no GUI). [core/src/forensics.rs]

## Notes
- Merge: Merge branch 'main' of https://github.com/FakeNotess/modpackmaker

## Key files
- `//github.com`
- `index.toml`
- `.studio/metadata.json`
- `pack.toml`
- `.pw.toml`
- `core/src/manifest.rs`
- `src-tauri/tauri.conf.json`
- `core/src/forensics.rs`

## Open questions
- None logged yet.
