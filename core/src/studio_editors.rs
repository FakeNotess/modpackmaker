use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StudioAssetsSummary {
    pub kubejs_scripts: Vec<String>,
    pub other_scripting: Vec<String>,
    pub fancymenu_layouts: Vec<String>,
    pub other_ui_configs: Vec<String>,
    pub ftbquests_chapters: Vec<String>,
    pub ftbchunks_configs: Vec<String>,
    pub ftbranks_configs: Vec<String>,
    pub ftbteams_essentials_configs: Vec<String>,
    pub heracles_quests: Vec<String>,
    pub argonauts_configs: Vec<String>,
    pub cadmus_configs: Vec<String>,
    pub prometheus_configs: Vec<String>,
    pub other_progression: Vec<String>,
}

/// Scan the workspace for files belonging to Scripting (KubeJS, Custom Machinery, scripts),
/// UI & Menus (FancyMenu, Drippy Loading Screen, Item Obliterator, Controlling),
/// and Quests & Progression (FTB Quests, Heracles, Patchouli, Game Stages).
pub fn scan_studio_assets(workspace_dir: &Path) -> Result<StudioAssetsSummary> {
    let mut out = StudioAssetsSummary::default();

    // 1. Scripting & Recipes
    collect_matching(workspace_dir, "kubejs/server_scripts", &["js", "ts"], &mut out.kubejs_scripts);
    collect_matching(workspace_dir, "kubejs/client_scripts", &["js", "ts"], &mut out.kubejs_scripts);
    collect_matching(workspace_dir, "kubejs/startup_scripts", &["js", "ts"], &mut out.kubejs_scripts);
    collect_matching(workspace_dir, "scripts", &["zs", "js"], &mut out.other_scripting);
    collect_matching(workspace_dir, "config/custommachinery", &["json", "toml"], &mut out.other_scripting);

    // 2. UI, Menus & Presentation
    collect_matching(workspace_dir, "config/fancymenu/customization", &["txt"], &mut out.fancymenu_layouts);
    collect_matching(workspace_dir, "config/drippyloadingscreen", &["txt", "cfg", "toml"], &mut out.other_ui_configs);
    for candidate in [
        "config/item_obliterator.json5",
        "config/item_obliterator.json",
        "config/controlling.toml",
        "config/fancymenu/config.txt",
    ] {
        if workspace_dir.join(candidate).is_file() {
            out.other_ui_configs.push(candidate.to_string());
        }
    }

    // 3. FTB Suite (FTB Quests, FTB Chunks, FTB Ranks, FTB Teams & Essentials)
    collect_matching(workspace_dir, "config/ftbquests/quests/chapters", &["snbt"], &mut out.ftbquests_chapters);
    if workspace_dir.join("config/ftbquests/quests/chapter_groups.snbt").is_file() {
        out.ftbquests_chapters.push("config/ftbquests/quests/chapter_groups.snbt".to_string());
    }
    collect_matching(workspace_dir, "config/ftbchunks", &["snbt", "toml"], &mut out.ftbchunks_configs);
    for c in [
        "config/ftbchunks-world.snbt",
        "config/ftbchunks-client.snbt",
        "serverconfig/ftbchunks-world.snbt",
    ] {
        if workspace_dir.join(c).is_file() {
            out.ftbchunks_configs.push(c.to_string());
        }
    }
    collect_matching(workspace_dir, "config/ftbranks", &["snbt"], &mut out.ftbranks_configs);
    collect_matching(workspace_dir, "serverconfig/ftbranks", &["snbt"], &mut out.ftbranks_configs);
    collect_matching(workspace_dir, "config/ftbteams", &["snbt"], &mut out.ftbteams_essentials_configs);
    for c in [
        "config/ftbessentials.snbt",
        "serverconfig/ftbessentials.snbt",
        "config/ftbteams-server.snbt",
    ] {
        if workspace_dir.join(c).is_file() {
            out.ftbteams_essentials_configs.push(c.to_string());
        }
    }
    collect_matching(workspace_dir, "config/heracles/quests", &["json"], &mut out.heracles_quests);
    if workspace_dir.join("config/heracles/groups.txt").is_file() {
        out.heracles_quests.push("config/heracles/groups.txt".to_string());
    }

    // 4. Project Odyssey Suite (Argonauts, Cadmus, Prometheus)
    collect_matching(workspace_dir, "config/argonauts", &["json", "json5", "toml"], &mut out.argonauts_configs);
    for c in ["config/argonauts.json", "config/argonauts.jsonc", "config/argonauts.toml"] {
        if workspace_dir.join(c).is_file() {
            out.argonauts_configs.push(c.to_string());
        }
    }
    collect_matching(workspace_dir, "config/cadmus", &["json", "json5", "toml"], &mut out.cadmus_configs);
    for c in ["config/cadmus.json", "config/cadmus.jsonc", "config/cadmus.toml"] {
        if workspace_dir.join(c).is_file() {
            out.cadmus_configs.push(c.to_string());
        }
    }
    collect_matching(workspace_dir, "config/prometheus", &["json", "json5", "toml"], &mut out.prometheus_configs);
    for c in ["config/prometheus.json", "config/prometheus.jsonc", "config/prometheus.toml"] {
        if workspace_dir.join(c).is_file() {
            out.prometheus_configs.push(c.to_string());
        }
    }

    collect_matching(workspace_dir, "patchouli_books", &["json"], &mut out.other_progression);
    collect_matching(workspace_dir, "kubejs/assets", &["json"], &mut out.other_progression);
    collect_matching(workspace_dir, "config/gamestages", &["json", "toml", "cfg"], &mut out.other_progression);

    out.kubejs_scripts.sort();
    out.other_scripting.sort();
    out.fancymenu_layouts.sort();
    out.other_ui_configs.sort();
    out.ftbquests_chapters.sort();
    out.ftbchunks_configs.sort();
    out.ftbranks_configs.sort();
    out.ftbteams_essentials_configs.sort();
    out.heracles_quests.sort();
    out.argonauts_configs.sort();
    out.cadmus_configs.sort();
    out.prometheus_configs.sort();
    out.other_progression.sort();

    Ok(out)
}

fn collect_matching(root: &Path, rel_dir: &str, exts: &[&str], out: &mut Vec<String>) {
    let dir = root.join(rel_dir);
    if !dir.is_dir() {
        return;
    }
    walk_collect(root, &dir, exts, out);
}

fn walk_collect(root: &Path, dir: &Path, exts: &[&str], out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_collect(root, &path, exts, out);
        } else if path.is_file() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if exts.iter().any(|e| *e == ext) {
                if let Ok(rel) = path.strip_prefix(root) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn scans_kubejs_fancymenu_ftbquests_and_heracles() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("kubejs/server_scripts")).unwrap();
        std::fs::write(dir.path().join("kubejs/server_scripts/recipes.js"), "").unwrap();
        std::fs::create_dir_all(dir.path().join("config/fancymenu/customization")).unwrap();
        std::fs::write(dir.path().join("config/fancymenu/customization/title.txt"), "").unwrap();
        std::fs::create_dir_all(dir.path().join("config/ftbquests/quests/chapters")).unwrap();
        std::fs::write(dir.path().join("config/ftbquests/quests/chapters/intro.snbt"), "").unwrap();
        std::fs::create_dir_all(dir.path().join("config/heracles/quests/intro")).unwrap();
        std::fs::write(dir.path().join("config/heracles/quests/intro/first.json"), "{}").unwrap();

        let summary = scan_studio_assets(dir.path()).unwrap();
        assert_eq!(summary.kubejs_scripts.len(), 1);
        assert_eq!(summary.fancymenu_layouts.len(), 1);
        assert_eq!(summary.ftbquests_chapters.len(), 1);
        assert_eq!(summary.heracles_quests.len(), 1);
    }
}
