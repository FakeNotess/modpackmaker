use crate::error::{CoreError, Result};
use git2::{IndexAddOption, Repository, Signature, StatusOptions};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn git_cmd(workspace_dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(workspace_dir);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn has_system_git() -> bool {
    let mut cmd = Command::new("git");
    cmd.arg("--version");
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

const MODPACK_GITIGNORE: &str = r#"# Modpack Studio smart .gitignore
# Track pack.toml, index.toml, mods/*.pw.toml, config/, kubejs/, defaultconfigs/, datapacks/
mods/*.jar
mods/*.jar.disabled
saves/
logs/
crash-reports/
screenshots/
.studio/runners/
.studio/snapshots/
.studio/dumps/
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

/// Inspect Git repository status in `workspace_dir` (uses system `git`, falling back to built-in `libgit2`).
pub fn git_status(workspace_dir: &Path) -> GitStatusInfo {
    if !workspace_dir.join(".git").exists() {
        return GitStatusInfo {
            is_repo: false,
            branch: String::new(),
            changes: Vec::new(),
        };
    }

    if has_system_git() {
        let branch = git_cmd(workspace_dir)
            .args(["branch", "--show-current"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();

        let changes = git_cmd(workspace_dir)
            .args(["status", "--short"])
            .output()
            .ok()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .map(ToString::to_string)
                    .collect()
            })
            .unwrap_or_default();

        return GitStatusInfo {
            is_repo: true,
            branch,
            changes,
        };
    }

    git2_status(workspace_dir)
}

fn git2_status(workspace_dir: &Path) -> GitStatusInfo {
    let Ok(repo) = Repository::open(workspace_dir) else {
        return GitStatusInfo {
            is_repo: false,
            branch: String::new(),
            changes: Vec::new(),
        };
    };

    let branch = repo
        .head()
        .ok()
        .and_then(|h| h.shorthand().map(ToString::to_string))
        .unwrap_or_else(|| "main".to_string());

    let mut opts = StatusOptions::new();
    opts.include_untracked(true).recurse_untracked_dirs(true);
    let mut changes = Vec::new();
    if let Ok(statuses) = repo.statuses(Some(&mut opts)) {
        for entry in statuses.iter() {
            let Some(path) = entry.path() else {
                continue;
            };
            let s = entry.status();
            let code = if s.is_wt_new() || s.is_index_new() {
                "??"
            } else if s.is_wt_deleted() || s.is_index_deleted() {
                " D"
            } else if s.is_wt_modified() || s.is_index_modified() {
                " M"
            } else {
                continue;
            };
            changes.push(format!("{code} {path}"));
        }
    }

    GitStatusInfo {
        is_repo: true,
        branch,
        changes,
    }
}

/// Initialize a Git repository in `workspace_dir` with a modpack-friendly `.gitignore`.
/// Falls back seamlessly to built-in `libgit2` if system `git` is not installed.
pub fn git_init_modpack(workspace_dir: &Path) -> Result<GitStatusInfo> {
    if has_system_git() {
        let out = git_cmd(workspace_dir).arg("init").output()?;
        if !out.status.success() {
            return Err(CoreError::Other(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
    } else {
        git2_init_modpack(workspace_dir)?;
    }

    let gitignore_path = workspace_dir.join(".gitignore");
    if !gitignore_path.exists() {
        std::fs::write(gitignore_path, MODPACK_GITIGNORE)?;
    }

    Ok(git_status(workspace_dir))
}

fn git2_init_modpack(workspace_dir: &Path) -> Result<()> {
    Repository::init(workspace_dir)
        .map_err(|e| CoreError::Other(format!("libgit2 init failed: {e}")))?;
    Ok(())
}

/// Stage all tracked/unignored files and commit with `message`.
/// Falls back seamlessly to built-in `libgit2` if system `git` is not installed.
pub fn git_commit_all(workspace_dir: &Path, message: &str) -> Result<String> {
    let msg = message.trim();
    if msg.is_empty() {
        return Err(CoreError::Other("Commit message cannot be empty.".to_string()));
    }

    if has_system_git() {
        let add = git_cmd(workspace_dir).args(["add", "-A"]).output()?;
        if !add.status.success() {
            return Err(CoreError::Other(
                String::from_utf8_lossy(&add.stderr).trim().to_string(),
            ));
        }

        let commit = git_cmd(workspace_dir)
            .args(["commit", "-m", msg])
            .output()?;
        if !commit.status.success() {
            let err = String::from_utf8_lossy(&commit.stderr).trim().to_string();
            let out = String::from_utf8_lossy(&commit.stdout).trim().to_string();
            return Err(CoreError::Other(if err.is_empty() { out } else { err }));
        }

        return Ok(String::from_utf8_lossy(&commit.stdout).trim().to_string());
    }

    git2_commit_all(workspace_dir, msg)
}

fn git2_commit_all(workspace_dir: &Path, msg: &str) -> Result<String> {
    let repo = Repository::open(workspace_dir)
        .map_err(|e| CoreError::Other(format!("libgit2 open failed: {e}")))?;
    let mut index = repo
        .index()
        .map_err(|e| CoreError::Other(format!("libgit2 index failed: {e}")))?;
    index
        .add_all(["*"].iter(), IndexAddOption::DEFAULT, None)
        .map_err(|e| CoreError::Other(format!("libgit2 add_all failed: {e}")))?;
    index
        .write()
        .map_err(|e| CoreError::Other(format!("libgit2 index write failed: {e}")))?;

    let tree_id = index
        .write_tree()
        .map_err(|e| CoreError::Other(format!("libgit2 write_tree failed: {e}")))?;
    let tree = repo
        .find_tree(tree_id)
        .map_err(|e| CoreError::Other(format!("libgit2 find_tree failed: {e}")))?;

    let sig = repo
        .signature()
        .or_else(|_| Signature::now("Modpack Studio", "studio@local"))
        .map_err(|e| CoreError::Other(format!("libgit2 signature failed: {e}")))?;

    let parents: Vec<git2::Commit<'_>> = repo
        .head()
        .ok()
        .and_then(|h| h.peel_to_commit().ok())
        .into_iter()
        .collect();
    let parent_refs: Vec<&git2::Commit<'_>> = parents.iter().collect();

    let oid = repo
        .commit(Some("HEAD"), &sig, &sig, msg, &tree, &parent_refs)
        .map_err(|e| CoreError::Other(format!("libgit2 commit failed: {e}")))?;

    Ok(format!("[libgit2 {:.7}] {msg}", oid.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn libgit2_fallback_init_status_and_commit_work_without_git_cli() {
        let dir = tempdir().unwrap();
        git2_init_modpack(dir.path()).unwrap();
        std::fs::write(dir.path().join("pack.toml"), "name = \"Test\"\n").unwrap();

        let status = git2_status(dir.path());
        assert!(status.is_repo);
        assert!(status.changes.iter().any(|c| c.contains("pack.toml")));

        let commit_out = git2_commit_all(dir.path(), "Initial pack commit").unwrap();
        assert!(commit_out.contains("Initial pack commit"));

        let after = git2_status(dir.path());
        assert!(after.changes.is_empty());
    }
}
