use crate::error::{CoreError, Result};
use std::path::Path;
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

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

/// True when `workspace_dir` already contains a Git repository.
pub fn is_git_repo(workspace_dir: &Path) -> bool {
    workspace_dir.join(".git").exists()
}

/// Write a modpack `.gitignore` (if missing) and run `git init` via the system `git` CLI.
pub fn init_modpack_git(workspace_dir: &Path) -> Result<String> {
    let gitignore_path = workspace_dir.join(".gitignore");
    if !gitignore_path.exists() {
        std::fs::write(&gitignore_path, MODPACK_GITIGNORE)?;
    }

    let mut cmd = Command::new("git");
    cmd.arg("init").current_dir(workspace_dir);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| {
        CoreError::Other(format!(
            "System `git` not found ({e}). Install Git, then retry."
        ))
    })?;
    if !out.status.success() {
        return Err(CoreError::Other(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn init_writes_gitignore_and_creates_repo_when_git_installed() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join(".gitignore"), "custom\n").unwrap();
        let res = init_modpack_git(dir.path());

        // Existing .gitignore is never overwritten
        let ignore = std::fs::read_to_string(dir.path().join(".gitignore")).unwrap();
        assert_eq!(ignore, "custom\n");

        let git_available = Command::new("git").arg("--version").output().is_ok();
        if git_available {
            assert!(res.is_ok(), "git init failed: {res:?}");
            assert!(is_git_repo(dir.path()));
        } else {
            assert!(res.is_err());
        }

        let fresh = tempdir().unwrap();
        let _ = init_modpack_git(fresh.path());
        let written = std::fs::read_to_string(fresh.path().join(".gitignore")).unwrap();
        assert!(written.contains("mods/*.jar"));
    }
}
