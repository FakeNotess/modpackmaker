use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextMatch {
    pub relative_path: String,
    pub line_number: usize,
    pub line_text: String,
}

/// Case-insensitive text search across `config/`, `defaultconfigs/`, `kubejs/`, `datapacks/`,
/// `pack.toml`, and `options.txt`.
pub fn search_workspace_text(
    workspace_dir: &Path,
    query: &str,
    max_results: usize,
) -> Result<Vec<TextMatch>> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return Ok(Vec::new());
    }

    let cap = max_results.clamp(1, 500);
    let mut matches = Vec::new();

    for root_file in ["pack.toml", "options.txt"] {
        let path = workspace_dir.join(root_file);
        if path.is_file() {
            scan_file(workspace_dir, &path, &needle, cap, &mut matches);
        }
    }

    for folder in ["config", "defaultconfigs", "kubejs", "datapacks"] {
        let dir = workspace_dir.join(folder);
        if dir.is_dir() {
            scan_dir(workspace_dir, &dir, &needle, cap, &mut matches)?;
        }
        if matches.len() >= cap {
            break;
        }
    }

    Ok(matches)
}

fn scan_dir(
    root: &Path,
    dir: &Path,
    needle: &str,
    cap: usize,
    out: &mut Vec<TextMatch>,
) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        if out.len() >= cap {
            break;
        }
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            scan_dir(root, &path, needle, cap, out)?;
        } else if path.is_file() {
            let meta = entry.metadata()?;
            if meta.len() > 1024 * 1024 {
                continue;
            }
            scan_file(root, &path, needle, cap, out);
        }
    }
    Ok(())
}

fn scan_file(root: &Path, path: &Path, needle: &str, cap: usize, out: &mut Vec<TextMatch>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let rel = path
        .strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/");

    for (idx, line) in text.lines().enumerate() {
        if line.to_ascii_lowercase().contains(needle) {
            out.push(TextMatch {
                relative_path: rel.clone(),
                line_number: idx + 1,
                line_text: line.trim().chars().take(160).collect(),
            });
            if out.len() >= cap {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn finds_matches_in_configs_and_kubejs() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("kubejs/server_scripts")).unwrap();
        std::fs::write(
            dir.path().join("kubejs/server_scripts/recipes.js"),
            "event.remove({ output: 'minecraft:diamond_sword' })\n",
        )
        .unwrap();

        let hits = search_workspace_text(dir.path(), "diamond_sword", 50).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].relative_path, "kubejs/server_scripts/recipes.js");
        assert_eq!(hits[0].line_number, 1);
    }
}
