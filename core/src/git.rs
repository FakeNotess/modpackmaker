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
pub struct GitFileChange {
    pub path: String,
    pub status: String, // "M" | "A" | "D" | "R" | "?"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitCommitEntry {
    pub hash: String,
    pub short_hash: String,
    pub author: String,
    pub date: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitFileDiff {
    pub path: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitStatusInfo {
    pub is_repo: bool,
    pub branch: String,
    pub changes: Vec<String>,
    #[serde(default)]
    pub staged: Vec<GitFileChange>,
    #[serde(default)]
    pub unstaged: Vec<GitFileChange>,
    #[serde(default)]
    pub branches: Vec<String>,
    #[serde(default)]
    pub ahead: usize,
    #[serde(default)]
    pub behind: usize,
    #[serde(default)]
    pub remote_url: Option<String>,
    #[serde(default)]
    pub commits: Vec<GitCommitEntry>,
}

/// Inspect full VS Code-style Git status, staged/unstaged changes, branches, ahead/behind,
/// remote URL, and recent commit log (uses system `git` with built-in `libgit2` fallback).
pub fn git_status(workspace_dir: &Path) -> GitStatusInfo {
    if !workspace_dir.join(".git").exists() {
        return GitStatusInfo {
            is_repo: false,
            branch: String::new(),
            changes: Vec::new(),
            staged: Vec::new(),
            unstaged: Vec::new(),
            branches: Vec::new(),
            ahead: 0,
            behind: 0,
            remote_url: None,
            commits: Vec::new(),
        };
    }

    if !has_system_git() {
        return git2_status(workspace_dir);
    }

    let branch = git_cmd(workspace_dir)
        .args(["branch", "--show-current"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    let porcelain = git_cmd(workspace_dir)
        .args(["status", "--porcelain=v1", "-uall"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();

    let mut changes = Vec::new();
    let mut staged = Vec::new();
    let mut unstaged = Vec::new();

    for line in porcelain.lines() {
        if line.len() < 4 {
            continue;
        }
        changes.push(line.to_string());
        let bytes = line.as_bytes();
        let x = bytes[0] as char;
        let y = bytes[1] as char;
        let path = line[3..].trim().trim_matches('"').to_string();

        if x == '?' && y == '?' {
            unstaged.push(GitFileChange {
                path,
                status: "?".to_string(),
            });
            continue;
        }
        if x != ' ' && x != '?' {
            staged.push(GitFileChange {
                path: path.clone(),
                status: x.to_string(),
            });
        }
        if y != ' ' && y != '?' {
            unstaged.push(GitFileChange {
                path,
                status: y.to_string(),
            });
        }
    }

    let branches: Vec<String> = git_cmd(workspace_dir)
        .args(["branch", "--format=%(refname:short)"])
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let (ahead, behind) = git_cmd(workspace_dir)
        .args(["rev-list", "--left-right", "--count", "HEAD...@{upstream}"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            let mut parts = s.split_whitespace();
            let a = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            let b = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            (a, b)
        })
        .unwrap_or((0, 0));

    let remote_url = git_cmd(workspace_dir)
        .args(["remote", "get-url", "origin"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());

    let commits = git_cmd(workspace_dir)
        .args([
            "log",
            "-n",
            "20",
            "--pretty=format:%H%x1f%h%x1f%an%x1f%ar%x1f%s",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter_map(|l| {
                    let parts: Vec<&str> = l.split('\x1f').collect();
                    if parts.len() == 5 {
                        Some(GitCommitEntry {
                            hash: parts[0].to_string(),
                            short_hash: parts[1].to_string(),
                            author: parts[2].to_string(),
                            date: parts[3].to_string(),
                            message: parts[4].to_string(),
                        })
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    GitStatusInfo {
        is_repo: true,
        branch,
        changes,
        staged,
        unstaged,
        branches,
        ahead,
        behind,
        remote_url,
        commits,
    }
}

fn git2_status(workspace_dir: &Path) -> GitStatusInfo {
    let Ok(repo) = Repository::open(workspace_dir) else {
        return GitStatusInfo {
            is_repo: false,
            branch: String::new(),
            changes: Vec::new(),
            staged: Vec::new(),
            unstaged: Vec::new(),
            branches: Vec::new(),
            ahead: 0,
            behind: 0,
            remote_url: None,
            commits: Vec::new(),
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
    let mut staged = Vec::new();
    let mut unstaged = Vec::new();

    if let Ok(statuses) = repo.statuses(Some(&mut opts)) {
        for entry in statuses.iter() {
            let Some(path) = entry.path() else {
                continue;
            };
            let s = entry.status();
            if s.is_index_new() {
                staged.push(GitFileChange {
                    path: path.to_string(),
                    status: "A".to_string(),
                });
                changes.push(format!("A  {path}"));
            } else if s.is_index_modified() {
                staged.push(GitFileChange {
                    path: path.to_string(),
                    status: "M".to_string(),
                });
                changes.push(format!("M  {path}"));
            } else if s.is_index_deleted() {
                staged.push(GitFileChange {
                    path: path.to_string(),
                    status: "D".to_string(),
                });
                changes.push(format!("D  {path}"));
            }
            if s.is_wt_new() {
                unstaged.push(GitFileChange {
                    path: path.to_string(),
                    status: "?".to_string(),
                });
                changes.push(format!("?? {path}"));
            } else if s.is_wt_modified() {
                unstaged.push(GitFileChange {
                    path: path.to_string(),
                    status: "M".to_string(),
                });
                changes.push(format!(" M {path}"));
            } else if s.is_wt_deleted() {
                unstaged.push(GitFileChange {
                    path: path.to_string(),
                    status: "D".to_string(),
                });
                changes.push(format!(" D {path}"));
            }
        }
    }

    GitStatusInfo {
        is_repo: true,
        branch: branch.clone(),
        changes,
        staged,
        unstaged,
        branches: vec![branch],
        ahead: 0,
        behind: 0,
        remote_url: None,
        commits: Vec::new(),
    }
}

/// Initialize a Git repository in `workspace_dir` with a modpack-friendly `.gitignore`.
pub fn git_init_modpack(workspace_dir: &Path) -> Result<GitStatusInfo> {
    if has_system_git() {
        let out = git_cmd(workspace_dir).arg("init").output()?;
        if !out.status.success() {
            return Err(CoreError::Other(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
    } else {
        Repository::init(workspace_dir)
            .map_err(|e| CoreError::Other(format!("libgit2 init failed: {e}")))?;
    }

    let gitignore_path = workspace_dir.join(".gitignore");
    if !gitignore_path.exists() {
        std::fs::write(gitignore_path, MODPACK_GITIGNORE)?;
    }

    Ok(git_status(workspace_dir))
}

/// Stage a single file path.
pub fn git_stage_file(workspace_dir: &Path, rel_path: &str) -> Result<GitStatusInfo> {
    if has_system_git() {
        let out = git_cmd(workspace_dir)
            .args(["add", "--", rel_path])
            .output()?;
        if !out.status.success() {
            return Err(CoreError::Other(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
    } else {
        let repo = Repository::open(workspace_dir)
            .map_err(|e| CoreError::Other(format!("libgit2 open failed: {e}")))?;
        let mut idx = repo
            .index()
            .map_err(|e| CoreError::Other(format!("libgit2 index failed: {e}")))?;
        idx.add_path(Path::new(rel_path))
            .map_err(|e| CoreError::Other(format!("libgit2 add_path failed: {e}")))?;
        idx.write()
            .map_err(|e| CoreError::Other(format!("libgit2 index write failed: {e}")))?;
    }
    Ok(git_status(workspace_dir))
}

/// Stage all changes (`git add -A`).
pub fn git_stage_all(workspace_dir: &Path) -> Result<GitStatusInfo> {
    if has_system_git() {
        let out = git_cmd(workspace_dir).args(["add", "-A"]).output()?;
        if !out.status.success() {
            return Err(CoreError::Other(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
    } else {
        let repo = Repository::open(workspace_dir)
            .map_err(|e| CoreError::Other(format!("libgit2 open failed: {e}")))?;
        let mut idx = repo
            .index()
            .map_err(|e| CoreError::Other(format!("libgit2 index failed: {e}")))?;
        idx.add_all(["*"].iter(), IndexAddOption::DEFAULT, None)
            .map_err(|e| CoreError::Other(format!("libgit2 add_all failed: {e}")))?;
        idx.write()
            .map_err(|e| CoreError::Other(format!("libgit2 index write failed: {e}")))?;
    }
    Ok(git_status(workspace_dir))
}

/// Unstage a single file path.
pub fn git_unstage_file(workspace_dir: &Path, rel_path: &str) -> Result<GitStatusInfo> {
    if has_system_git() {
        let out = git_cmd(workspace_dir)
            .args(["reset", "HEAD", "--", rel_path])
            .output()?;
        if !out.status.success() {
            // Unborn HEAD fallback (`git rm --cached`)
            let _ = git_cmd(workspace_dir)
                .args(["rm", "--cached", "--", rel_path])
                .output();
        }
    } else {
        let repo = Repository::open(workspace_dir)
            .map_err(|e| CoreError::Other(format!("libgit2 open failed: {e}")))?;
        let head = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
        repo.reset_default(head.as_ref().map(|c| c.as_object()), [rel_path])
            .map_err(|e| CoreError::Other(format!("libgit2 unstage failed: {e}")))?;
    }
    Ok(git_status(workspace_dir))
}

/// Unstage all staged files.
pub fn git_unstage_all(workspace_dir: &Path) -> Result<GitStatusInfo> {
    if has_system_git() {
        let out = git_cmd(workspace_dir).args(["reset", "HEAD"]).output()?;
        if !out.status.success() {
            let _ = git_cmd(workspace_dir)
                .args(["rm", "-r", "--cached", "."])
                .output();
        }
    } else {
        let repo = Repository::open(workspace_dir)
            .map_err(|e| CoreError::Other(format!("libgit2 open failed: {e}")))?;
        let head = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
        repo.reset_default(head.as_ref().map(|c| c.as_object()), ["*"])
            .map_err(|e| CoreError::Other(format!("libgit2 unstage all failed: {e}")))?;
    }
    Ok(git_status(workspace_dir))
}

/// Discard working-tree edits for `rel_path` (reverts tracked file or removes untracked file).
pub fn git_discard_file(workspace_dir: &Path, rel_path: &str) -> Result<GitStatusInfo> {
    if rel_path.contains("..") {
        return Err(CoreError::Other("Invalid relative path.".to_string()));
    }
    if has_system_git() {
        let checkout = git_cmd(workspace_dir)
            .args(["checkout", "--", rel_path])
            .output()?;
        if !checkout.status.success() {
            // Untracked file: remove from disk
            let full = workspace_dir.join(rel_path);
            if full.is_file() {
                std::fs::remove_file(full)?;
            } else if full.is_dir() {
                std::fs::remove_dir_all(full)?;
            }
        }
    } else {
        let full = workspace_dir.join(rel_path);
        if full.is_file() {
            std::fs::remove_file(full)?;
        }
    }
    Ok(git_status(workspace_dir))
}

/// Return before/after text for side-by-side Diff Viewer (`HEAD` vs staged or working tree).
pub fn git_file_diff(workspace_dir: &Path, rel_path: &str, staged: bool) -> Result<GitFileDiff> {
    let before = if has_system_git() {
        git_cmd(workspace_dir)
            .args(["show", &format!("HEAD:{rel_path}")])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default()
    } else {
        String::new()
    };

    let after = if staged && has_system_git() {
        git_cmd(workspace_dir)
            .args(["show", &format!(":{rel_path}")])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default()
    } else {
        std::fs::read_to_string(workspace_dir.join(rel_path)).unwrap_or_default()
    };

    Ok(GitFileDiff {
        path: rel_path.to_string(),
        before,
        after,
    })
}

/// Commit staged changes (or stage all first if nothing is staged — VS Code smart commit),
/// with optional `amend`.
pub fn git_commit_staged(workspace_dir: &Path, message: &str, amend: bool) -> Result<String> {
    let msg = message.trim();
    if msg.is_empty() {
        return Err(CoreError::Other("Commit message cannot be empty.".to_string()));
    }
    let st = git_status(workspace_dir);
    if st.staged.is_empty() && !amend {
        git_stage_all(workspace_dir)?;
    }

    if has_system_git() {
        let mut args = vec!["commit", "-m", msg];
        if amend {
            args.push("--amend");
        }
        let commit = git_cmd(workspace_dir).args(&args).output()?;
        if !commit.status.success() {
            let err = String::from_utf8_lossy(&commit.stderr).trim().to_string();
            let out = String::from_utf8_lossy(&commit.stdout).trim().to_string();
            return Err(CoreError::Other(if err.is_empty() { out } else { err }));
        }
        return Ok(String::from_utf8_lossy(&commit.stdout).trim().to_string());
    }

    git2_commit_all(workspace_dir, msg)
}

/// Stage all tracked/unignored files and commit with `message`.
pub fn git_commit_all(workspace_dir: &Path, message: &str) -> Result<String> {
    git_stage_all(workspace_dir)?;
    git_commit_staged(workspace_dir, message, false)
}

/// Switch to an existing branch or create & switch to a new branch (`create_new == true`).
pub fn git_checkout_branch(
    workspace_dir: &Path,
    branch_name: &str,
    create_new: bool,
) -> Result<GitStatusInfo> {
    let name = branch_name.trim();
    if name.is_empty() {
        return Err(CoreError::Other("Branch name cannot be empty.".to_string()));
    }
    let mut cmd = git_cmd(workspace_dir);
    if create_new {
        cmd.args(["checkout", "-b", name]);
    } else {
        cmd.args(["checkout", name]);
    }
    let out = cmd.output()?;
    if !out.status.success() {
        return Err(CoreError::Other(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    Ok(git_status(workspace_dir))
}

/// Pull from upstream remote (`git pull`).
pub fn git_pull(workspace_dir: &Path) -> Result<String> {
    let out = git_cmd(workspace_dir).arg("pull").output()?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !out.status.success() {
        return Err(CoreError::Other(if stderr.is_empty() { stdout } else { stderr }));
    }
    Ok(if stdout.is_empty() { "Up to date.".to_string() } else { stdout })
}

/// Push to upstream remote (`git push`).
pub fn git_push(workspace_dir: &Path) -> Result<String> {
    let out = git_cmd(workspace_dir).arg("push").output()?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !out.status.success() {
        return Err(CoreError::Other(if stderr.is_empty() { stdout } else { stderr }));
    }
    Ok(if stdout.is_empty() { "Pushed to remote.".to_string() } else { stdout })
}

/// Stash uncommitted working-tree changes (`git stash push -u`).
pub fn git_stash_push(workspace_dir: &Path, message: Option<&str>) -> Result<String> {
    let mut args = vec!["stash", "push", "-u"];
    if let Some(m) = message.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("-m");
        args.push(m);
    }
    let out = git_cmd(workspace_dir).args(&args).output()?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !out.status.success() {
        return Err(CoreError::Other(if stderr.is_empty() { stdout } else { stderr }));
    }
    Ok(stdout)
}

/// Pop most recent stash (`git stash pop`).
pub fn git_stash_pop(workspace_dir: &Path) -> Result<String> {
    let out = git_cmd(workspace_dir).args(["stash", "pop"]).output()?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !out.status.success() {
        return Err(CoreError::Other(if stderr.is_empty() { stdout } else { stderr }));
    }
    Ok(stdout)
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
        Repository::init(dir.path()).unwrap();
        std::fs::write(dir.path().join("pack.toml"), "name = \"Test\"\n").unwrap();

        let status = git2_status(dir.path());
        assert!(status.is_repo);
        assert!(status.unstaged.iter().any(|c| c.path == "pack.toml"));

        let commit_out = git2_commit_all(dir.path(), "Initial pack commit").unwrap();
        assert!(commit_out.contains("Initial pack commit"));

        let after = git2_status(dir.path());
        assert!(after.unstaged.is_empty());
        assert!(after.staged.is_empty());
    }

    #[test]
    fn vscode_git_stage_unstage_diff_branch_and_discard() {
        if !has_system_git() {
            return;
        }
        let dir = tempdir().unwrap();
        git_init_modpack(dir.path()).unwrap();
        let _ = git_cmd(dir.path())
            .args(["config", "user.name", "Test User"])
            .output();
        let _ = git_cmd(dir.path())
            .args(["config", "user.email", "test@example.com"])
            .output();

        std::fs::write(dir.path().join("pack.toml"), "name = \"V1\"\n").unwrap();
        let st = git_stage_file(dir.path(), "pack.toml").unwrap();
        assert!(st.staged.iter().any(|c| c.path == "pack.toml"));

        let st_unstaged = git_unstage_file(dir.path(), "pack.toml").unwrap();
        assert!(st_unstaged.staged.is_empty());

        git_commit_all(dir.path(), "feat: initial pack").unwrap();
        std::fs::write(dir.path().join("pack.toml"), "name = \"V2\"\n").unwrap();

        let diff = git_file_diff(dir.path(), "pack.toml", false).unwrap();
        assert!(diff.before.contains("V1"));
        assert!(diff.after.contains("V2"));

        git_discard_file(dir.path(), "pack.toml").unwrap();
        let restored = std::fs::read_to_string(dir.path().join("pack.toml")).unwrap();
        assert!(restored.contains("V1"));

        let st_branch = git_checkout_branch(dir.path(), "feature/balance", true).unwrap();
        assert_eq!(st_branch.branch, "feature/balance");
        assert!(!st_branch.commits.is_empty());
    }
}
