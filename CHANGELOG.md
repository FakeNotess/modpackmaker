# Changelog

All notable changes to **Modpack Studio** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-12-09

### Added
- **Unified 6-Page Desktop Shell:** `Mods`, `Configs`, `Tweaker`, `Testing & Crashes`, `Backups`, and `Export & Tools` with 3 Studio themes, Command Palette (`Ctrl+K`), and keyboard shortcut reference (`Ctrl+/`).
- **External-App Handoff:** Auto-detects and launches VS Code, Cursor, Zed, VSCodium, Sublime Text, Notepad++, Prism Launcher, Modrinth App, CurseForge App (including Overwolf), GitHub Desktop, Fork, Git Bash, and Windows Terminal / PowerShell, plus OS browser URL handoff.
- **Cross-Platform Mod Management:** Parallel Modrinth + CurseForge search (including zero-API-key CurseForge search via bundled `packwiz` sidecar), cross-platform duplicate culling, cross-platform install fallback, MCreator mod badges, and worldgen/dimension removal safety warnings.
- **Config Scope Sync & Keybind Auditor:** Visual TOML/JSON/JSON5/Properties editor, `saves/*/serverconfig/` → `defaultconfigs/` promotion, and keybind conflict auditor + default patch exporter.
- **6-Lens Tweaking Workbench:** SHA-256 cached SQLite indexer scanning base Minecraft (`data/minecraft/*`, `assets/minecraft/*`), `mods/*.jar`, cached `.pw.toml` JARs, and live overrides with centralized 1.20 vs. 1.21+ `McDataLayout` support across Recipes & Unify, Tags, Worldgen, Loot Tables, Combat & RPG, and Raw Datapack Explorer.
- **Testing, Spark Stress Profiling & Two-Tier Forensics:** Tier 1 deterministic crash/log forensics, Tier 2 deep AI forensics bundle, Diagnostic Suites A–E, DAG Auto-Bisect with 4 Symptom Oracles, and isolated Spark + GC stress suite over localhost `127.0.0.1` RCON.
- **Pre-Publish Compliance & FTB Quests i18n:** License & Modrinth compliance linter before `.mrpack` / CurseForge `.zip` / Server Pack export, plus FTB Quests `.snbt` localization extractor and missing-key exporter.
- **CLI & 12-Tool MCP Server:** Standalone `modpack` CLI and JSON-RPC 2.0 stdio MCP server exposing full workspace, tweaker, config, forensics, RCON, and quest i18n workflows.
- **Cross-Platform Installers & CI/CD:** GitHub Actions CI + multi-platform Release workflows producing Windows NSIS (`.exe`) & MSI (`.msi`), macOS Apple Silicon & Intel (`.dmg`), Linux (`.AppImage` & `.deb`), and standalone CLI archives.
