pub mod adopt;
pub mod bisect;
pub mod cache_db;
pub mod config_editor;
pub mod curseforge;
pub mod diagnostics_suite;
pub mod error;
pub mod export;
pub mod external_apps;
pub mod forensics;
pub mod ftb_quests_i18n;
pub mod git_init;
pub mod import;
pub mod jar_index;
pub mod java;
pub mod logs;
pub mod manifest;
pub mod mcp;
pub mod migrate;
pub mod model;
pub mod modrinth;
pub mod patch_writer;
pub mod rcon;
pub mod search;
pub mod server_runner;
pub mod settings;
pub mod snapshot;
pub mod sync;
pub mod tweaker;
pub mod workspace;

use serde::{Deserialize, Serialize};

/// Basic metadata and health status for the Modpack Studio core library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub core_status: String,
}

/// Returns static metadata and readiness status for the core workspace.
pub fn app_info() -> AppInfo {
    AppInfo {
        name: "Modpack Studio".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        core_status: "modpack-core initialized and ready".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_returns_expected_metadata() {
        let info = app_info();
        assert_eq!(info.name, "Modpack Studio");
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert!(!info.core_status.is_empty());
    }
}
