use crate::error::{CoreError, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

const MODPACK_GITIGNORE: &str = r#"# Modpack Studio smart .gitignore
# Track pack.toml, pack.lock, config/, kubejs/, defaultconfigs/, datapacks/
mods/*.jar
mods/*.jar.disabled
saves/
logs/
crash-reports/
screenshots/
.modpack-studio/
*.mrpack
*.zip
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitStatusInfo {
    pub is_repo: bool,
    pub branch: String,
    pub changes: Vec<String>,
}

/// Inspect Git repository status in `workspace_dir`.
pub fn git_status(workspace_dir: &Path) -> GitStatusInfo {
    if !workspace_dir.join(".git").exists() {
        return GitStatusInfo {
            is_repo: false,
            branch: String::new(),
            changes: Vec::new(),
        };
    }

    let branch = Command::new("git")
        .args(["branch", "--show-current"])
        .current_dir(workspace_dir)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    let changes = Command::new("git")
        .args(["status", "--short"])
        .current_dir(workspace_dir)
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();

    GitStatusInfo {
        is_repo: true,
        branch,
        changes,
    }
}

/// Initialize a Git repository in `workspace_dir` with a modpack-friendly `.gitignore`.
pub fn git_init_modpack(workspace_dir: &Path) -> Result<GitStatusInfo> {
    let out = Command::new("git")
        .arg("init")
        .current_dir(workspace_dir)
        .output()?;
    if !out.status.success() {
        return Err(CoreError::Other(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }

    let gitignore_path = workspace_dir.join(".gitignore");
    if !gitignore_path.exists() {
        std::fs::write(gitignore_path, MODPACK_GITIGNORE)?;
    }

    Ok(git_status(workspace_dir))
}

/// Stage all tracked/unignored files and commit with `message`.
pub fn git_commit_all(workspace_dir: &Path, message: &str) -> Result<String> {
    let msg = message.trim();
    if msg.is_empty() {
        return Err(CoreError::Other("Commit message cannot be empty.".to_string()));
    }
    let add = Command::new("git")
        .args(["add", "-A"])
        .current_dir(workspace_dir)
        .output()?;
    if !add.status.success() {
        return Err(CoreError::Other(
            String::from_utf8_lossy(&add.stderr).trim().to_string(),
        ));
    }

    let commit = Command::new("git")
        .args(["commit", "-m", msg])
        .current_dir(workspace_dir)
        .output()?;
    if !commit.status.success() {
        let err = String::from_utf8_lossy(&commit.stderr).trim().to_string();
        let out = String::from_utf8_lossy(&commit.stdout).trim().to_string();
        return Err(CoreError::Other(if err.is_empty() { out } else { err }));
    }

    Ok(String::from_utf8_lossy(&commit.stdout).trim().to_string())
}
